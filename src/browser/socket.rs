//! Talks to a browser over its debugging connection: JSON in a WebSocket.
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

/// Larger than any picture of a page.
const LONGEST: u64 = 256 << 20;

/// The sending side, which several threads may use.
pub struct Sender {
    stream: Mutex<TcpStream>,
    last: AtomicU64,
    /// The page that messages are for. Without one they go to whatever the address names.
    pub page: OnceLock<String>,
}

pub struct Receiver {
    stream: BufReader<TcpStream>,
    sender: Arc<Sender>,
}

/// Splits `ws://host:port/path`.
fn parts(address: &str) -> Result<(&str, &str)> {
    let rest = address
        .split_once("://")
        .filter(|(scheme, _)| matches!(*scheme, "ws" | "http"))
        .with_context(|| format!("{address} is not a ws:// or http:// address"))?
        .1;
    Ok(rest
        .find('/')
        .map_or((rest, "/"), |slash| rest.split_at(slash)))
}

fn dial(host: &str) -> Result<TcpStream> {
    let stream =
        TcpStream::connect(host).with_context(|| format!("no browser answers at {host}"))?;
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    Ok(stream)
}

/// Reads the status line and headers of an answer, and returns the status and the length.
fn head(stream: &mut impl BufRead) -> Result<(String, Option<u64>)> {
    let mut status = String::new();
    stream.read_line(&mut status)?;
    let mut length = None;
    loop {
        let mut line = String::new();
        if stream.read_line(&mut line)? == 0 || line.trim().is_empty() {
            return Ok((status.trim().to_owned(), length));
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().ok();
        }
    }
}

/// The WebSocket address of a browser, given that, its http address or its port.
pub fn resolve(browser: &str) -> Result<String> {
    if browser.starts_with("ws://") {
        return Ok(browser.to_owned());
    }
    let address = match browser.parse::<u16>() {
        Ok(port) => format!("http://127.0.0.1:{port}"),
        Err(_) => browser.to_owned(),
    };
    let (host, _) = parts(&address)?;
    let mut stream = BufReader::new(dial(host)?);
    write!(
        stream.get_mut(),
        "GET /json/version HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
    )?;
    let (status, length) = head(&mut stream)?;
    ensure!(
        status.contains(" 200"),
        "{host} is not a browser's debugging address: {status}"
    );
    let mut body = vec![];
    stream
        .take(length.unwrap_or(1 << 20).min(1 << 20))
        .read_to_end(&mut body)?;
    let answer: Value = serde_json::from_slice(&body)?;
    answer["webSocketDebuggerUrl"]
        .as_str()
        .map(str::to_owned)
        .with_context(|| format!("{host} did not name its WebSocket address"))
}

pub fn connect(address: &str) -> Result<(Arc<Sender>, Receiver)> {
    let (host, path) = parts(address)?;
    let stream = dial(host)?;
    let mut reader = BufReader::with_capacity(1 << 18, stream.try_clone()?);
    // The key only proves that the other side speaks WebSocket, which its first message does too.
    write!(
        &stream,
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Key: a2luZXNjb3BlIHNheXMgaQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
    )?;
    let (status, _) = head(&mut reader)?;
    ensure!(
        status.contains(" 101"),
        "the browser refused the connection: {status}"
    );
    let sender = Arc::new(Sender {
        stream: Mutex::new(stream),
        last: AtomicU64::new(0),
        page: OnceLock::new(),
    });
    let receiver = Receiver {
        stream: reader,
        sender: sender.clone(),
    };
    Ok((sender, receiver))
}

impl Sender {
    /// Sends a request and returns its number, which the answer carries as `id`.
    pub fn send(&self, method: &str, params: Value) -> Result<u64> {
        self.send_in(self.page.get().map(String::as_str), method, params)
    }

    fn send_in(&self, page: Option<&str>, method: &str, params: Value) -> Result<u64> {
        let id = self.last.fetch_add(1, Ordering::Relaxed) + 1;
        let mut message = json!({ "id": id, "method": method, "params": params });
        if let Some(page) = page {
            message["sessionId"] = page.into();
        }
        self.write(1, message.to_string().as_bytes())?;
        Ok(id)
    }

    fn write(&self, kind: u8, data: &[u8]) -> Result<()> {
        let mut frame = vec![0x80 | kind];
        // Clients must mask what they send. A mask of zeros leaves it as it is.
        match data.len() {
            n if n < 126 => frame.push(0x80 | n as u8),
            n if n <= 0xffff => {
                frame.push(0x80 | 126);
                frame.extend((n as u16).to_be_bytes());
            }
            n => {
                frame.push(0x80 | 127);
                frame.extend((n as u64).to_be_bytes());
            }
        }
        frame.extend([0; 4]);
        frame.extend(data);
        let mut stream = self.stream.lock().unwrap_or_else(|e| e.into_inner());
        stream
            .write_all(&frame)
            .context("the browser closed the connection")
    }

    /// Ends the connection, also for whoever is reading.
    pub fn close(&self) {
        let stream = self.stream.lock().unwrap_or_else(|e| e.into_inner());
        let _ = stream.shutdown(std::net::Shutdown::Both);
    }
}

impl Receiver {
    /// Waits as long as it takes from now on, because a quiet page sends nothing.
    pub fn wait_forever(&self) -> Result<()> {
        Ok(self.stream.get_ref().set_read_timeout(None)?)
    }

    /// The next message, an answer or an event.
    pub fn next(&mut self) -> Result<Value> {
        let mut message = vec![];
        loop {
            let mut head = [0; 2];
            self.stream
                .read_exact(&mut head)
                .context("the browser closed the connection")?;
            let mut length = u64::from(head[1] & 127);
            if length >= 126 {
                let mut long = [0; 8];
                let bytes = if length == 126 { 2 } else { 8 };
                self.stream.read_exact(&mut long[8 - bytes..])?;
                length = u64::from_be_bytes(long);
            }
            ensure!(
                head[1] & 128 == 0 && length + message.len() as u64 <= LONGEST,
                "the browser sent something that is not a message"
            );
            let begin = message.len();
            message.resize(begin + length as usize, 0);
            self.stream.read_exact(&mut message[begin..])?;
            match head[0] & 15 {
                // Text, or more of it.
                0 | 1 if head[0] & 128 != 0 => return Ok(serde_json::from_slice(&message)?),
                0 | 1 => {}
                8 => bail!("the browser closed the connection"),
                kind => {
                    let data = message.split_off(begin);
                    if kind == 9 {
                        self.sender.write(10, &data)?;
                    }
                }
            }
        }
    }

    /// Asks and waits for the answer. Only for the time before the recording: events are dropped.
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        let page = self.sender.page.get().cloned();
        self.call_in(page.as_deref(), method, params)
    }

    pub fn call_in(&mut self, page: Option<&str>, method: &str, params: Value) -> Result<Value> {
        let id = self.sender.send_in(page, method, params)?;
        loop {
            let mut answer = self.next()?;
            if answer["id"] == id {
                if let Some(why) = answer["error"]["message"].as_str() {
                    bail!("the browser refused {method}: {why}");
                }
                return Ok(answer["result"].take());
            }
        }
    }
}

pub fn base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut count) = (0u32, 0);
    for c in text.bytes().take_while(|c| *c != b'=') {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = bits << 6 | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_split_and_checked() {
        assert_eq!(
            parts("ws://127.0.0.1:9/devtools/browser/a").unwrap(),
            ("127.0.0.1:9", "/devtools/browser/a")
        );
        assert_eq!(parts("http://[::1]:9222").unwrap(), ("[::1]:9222", "/"));
        assert!(parts("wss://example.com").is_err() && parts("9222x").is_err());
    }

    #[test]
    fn base64_is_read() {
        assert_eq!(base64("a2luZQ==").unwrap(), b"kine");
        assert_eq!(base64("a2luZXM=").unwrap(), b"kines");
        assert_eq!(base64("+/8A").unwrap(), [0xfb, 0xff, 0]);
        assert!(base64("a-b_").is_none());
    }

    /// A server that answers the greeting, splits a message and pings in between.
    #[test]
    fn messages_arrive_whole() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("ws://{}/x", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            assert!(head(&mut reader).unwrap().0.starts_with("GET /x "));
            stream
                .write_all(b"HTTP/1.1 101 Switching Protocols\r\n\r\n")
                .unwrap();
            let mut asked = [0; 6 + 35];
            reader.read_exact(&mut asked).unwrap();
            let long = format!("{{\"id\":1,\"result\":\"{}\"}}", "a".repeat(70_000));
            let (one, two) = long.as_bytes().split_at(5);
            stream.write_all(&[0x01, 5]).unwrap();
            stream.write_all(one).unwrap();
            stream.write_all(&[0x89, 2, b'h', b'i']).unwrap();
            stream.write_all(&[0x80, 127]).unwrap();
            stream.write_all(&(two.len() as u64).to_be_bytes()).unwrap();
            stream.write_all(two).unwrap();
            let mut pong = [0; 8];
            reader.read_exact(&mut pong).unwrap();
            assert_eq!(pong, [0x8a, 0x82, 0, 0, 0, 0, b'h', b'i']);
            String::from_utf8(asked[6..].to_vec()).unwrap()
        });
        let (_, mut receiver) = connect(&address).unwrap();
        let answer = receiver.call("A.b", json!({})).unwrap();
        assert_eq!(answer.as_str().unwrap().len(), 70_000);
        let asked: Value = serde_json::from_str(&server.join().unwrap()).unwrap();
        assert_eq!(asked["method"], "A.b");
        assert!(receiver.next().is_err());
    }
}
