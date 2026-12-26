//! Records a page through the browser's debugging connection. The browser sends a picture only
//! when the page was drawn anew, also without a window.
mod page;
mod socket;

use crate::analyze::{Analyzer, Flicker, Rect, SETTLE_SECONDS};
use crate::canvas::{Canvas, Pixels};
use crate::clip::{Click, Options, Page, Recorded, Visit, unix_time};
use crate::pointer::Pointer;
use crate::system::Film;
use anyhow::{Context, Result, bail, ensure};
use page::Snapshot;
use serde_json::{Value, json};
use socket::{Receiver, Sender};
use std::collections::HashMap;
use std::io::Read;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::mpsc::{RecvTimeoutError, sync_channel};
use std::time::{Duration, Instant};

/// Which page to record.
pub struct Target {
    /// The address of the browser: `ws://…`, `http://…` or a port.
    pub browser: String,
    /// A part of the page's address or title.
    pub page: Option<String>,
}

/// The pages of a recording, to name the places of what changed.
pub struct Pages {
    list: Vec<Snapshot>,
    presses: Vec<Press>,
}

/// The mouse button held down on something, which then often looks pressed.
struct Press {
    down: f64,
    /// When the browser had drawn it as it looks after the release.
    released: f64,
    /// Since when the page itself changed what was pressed, if it also changed it back.
    undone: Option<f64>,
    x: f64,
    y: f64,
}

impl Press {
    /// Whether this is only the pressed look. The page's own changes are not. One that fades in and
    /// out passes the same colours twice, so it can also begin in the middle.
    fn explains(&self, f: &Flicker, pages: &[Snapshot]) -> bool {
        let end = f.at + f.seconds;
        f.at >= self.down
            && f.at <= self.released + PRESS_DELAY
            && self.undone.is_none_or(|at| end <= at)
            && page::is_pressed(pages, self.down, self.x, self.y, f.area)
    }
}

impl Pages {
    pub fn name(&self, area: Rect, start: f64, end: f64) -> Option<String> {
        page::place(&self.list, area, start, end)
    }

    pub fn name_flicker(&self, f: &Flicker) -> Option<String> {
        self.name(f.area, f.at, f.at + f.seconds)
    }

    /// Whether something only looked pressed while it was clicked.
    pub fn is_press(&self, f: &Flicker) -> bool {
        self.presses.iter().any(|p| p.explains(f, &self.list))
    }

    pub fn list(&self) -> Vec<Page> {
        self.list.iter().map(Snapshot::page).collect()
    }
}

enum Message {
    Stop,
    Closed(String),
    Browser(Value),
}

/// Reports where the user or an agent clicks. It stays until the page goes away, so every recording
/// has a name of its own for `REPORT`, or it would also hear the listeners of those before it.
const CLICKS: &str = include_str!("clicks.js");

/// How long after the page a picture may show that something is not pressed any more.
const PRESS_DELAY: f64 = 0.05;

/// The least time between two frames. A Mac can't finish a video in which two share a moment.
const NEXT: f64 = 0.001;

/// How long the text of the last moment may take after the recording.
const LAST_PAGE: Duration = Duration::from_secs(1);

/// A picture of the page, as BGRX with even sides because H.264 needs them.
struct Picture {
    at: f64,
    /// Points of the page across the picture.
    points: f64,
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

impl Picture {
    fn read(params: &Value) -> Result<Self> {
        let data = params["data"]
            .as_str()
            .and_then(socket::base64)
            .context("the browser sent no picture")?;
        let mut decoder = png::Decoder::new(std::io::Cursor::new(data));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info()?;
        let mut rows = vec![
            0;
            reader
                .output_buffer_size()
                .context("the picture is too large")?
        ];
        let info = reader.next_frame(&mut rows)?;
        let size = info.color_type.samples();
        ensure!(size >= 3, "the browser sent a picture without colours");
        let (w, h) = (info.width as usize, info.height as usize);
        let (width, height) = (w.next_multiple_of(2), h.next_multiple_of(2));
        let mut pixels = Vec::with_capacity(width * height * 4);
        for y in 0..height {
            let row = &rows[y.min(h - 1) * info.line_size..][..w * size];
            pixels.extend(row.chunks_exact(size).flat_map(|p| [p[2], p[1], p[0], 255]));
            if width > w {
                pixels.extend_from_within(pixels.len() - 4..);
            }
        }
        let meta = &params["metadata"];
        Ok(Self {
            at: meta["timestamp"].as_f64().unwrap_or_else(unix_time),
            points: meta["deviceWidth"].as_f64().unwrap_or(w as f64),
            width,
            height,
            pixels,
        })
    }

    fn source(&self) -> Pixels<'_> {
        Pixels {
            data: &self.pixels,
            stride: self.width * 4,
            x: 0,
            y: 0,
        }
    }
}

/// Attaches to the page that was asked for, or to the one that is being looked at.
fn attach(target: &Target) -> Result<(std::sync::Arc<Sender>, Receiver)> {
    let address = socket::resolve(&target.browser)?;
    let (sender, mut receiver) = socket::connect(&address)?;
    if address.contains("/devtools/page/") {
        return Ok((sender, receiver));
    }
    let all = receiver.call("Target.getTargets", json!({}))?;
    let text = |t: &Value, key: &str| t[key].as_str().unwrap_or_default().to_owned();
    let pages: Vec<(String, String, String)> = all["targetInfos"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| t["type"] == "page")
        .map(|t| (text(t, "targetId"), text(t, "url"), text(t, "title")))
        .filter(|(_, url, _)| !url.starts_with("devtools://"))
        .filter(|(_, url, title)| {
            target
                .page
                .as_ref()
                .is_none_or(|p| url.contains(p.as_str()) || title.contains(p.as_str()))
        })
        .collect();
    let list = |pages: &[&(String, String, String)]| {
        pages
            .iter()
            .map(|(_, url, title)| format!("\n  {url}  {title}"))
            .collect::<String>()
    };
    let chosen = match pages.as_slice() {
        [] => bail!(
            "the browser has no {}page",
            if target.page.is_some() { "such " } else { "" }
        ),
        [only] => &only.0,
        many => {
            let mut seen = vec![];
            for page in many {
                let id = session(&mut receiver, &page.0)?;
                if is_visible(&mut receiver, Some(&id))? {
                    seen.push(page);
                }
                receiver.call("Target.detachFromTarget", json!({ "sessionId": id }))?;
            }
            match seen.as_slice() {
                [only] => &only.0,
                [] => bail!(
                    "choose one of these pages with --page:{}",
                    list(&many.iter().collect::<Vec<_>>())
                ),
                several => bail!("choose one of these pages with --page:{}", list(several)),
            }
        }
    };
    let id = session(&mut receiver, chosen)?;
    let _ = sender.page.set(id);
    Ok((sender, receiver))
}

fn session(receiver: &mut Receiver, target: &str) -> Result<String> {
    let attached = receiver.call(
        "Target.attachToTarget",
        json!({ "targetId": target, "flatten": true }),
    )?;
    let id = attached["sessionId"].as_str();
    Ok(id.context("the browser gave no session")?.to_owned())
}

fn is_visible(receiver: &mut Receiver, session: Option<&str>) -> Result<bool> {
    let seen = receiver.call_in(
        session,
        "Runtime.evaluate",
        json!({ "expression": "document.visibilityState === 'visible'" }),
    )?;
    Ok(seen["result"]["value"] == true)
}

pub fn record(
    target: &Target,
    options: &Options,
    folder: &Path,
    mut stop: UnixStream,
    mut ready: impl FnMut() -> Result<()>,
) -> Result<(Recorded, Pages)> {
    let (sender, mut receiver) = attach(target)?;
    // Without this, a page that is never drawn would look like one on which nothing happens.
    let page = sender.page.get().cloned();
    ensure!(
        is_visible(&mut receiver, page.as_deref())?,
        "this page is in the background, where the browser does not draw it"
    );
    receiver.call("Page.enable", json!({}))?;
    // Clicks are reported only to those who listen to scripts.
    receiver.call("Runtime.enable", json!({}))?;
    let report = format!("kine{}_{}", std::process::id(), (unix_time() * 1e6) as u64);
    receiver.call(
        "Runtime.addBinding",
        json!({ "name": report, "executionContextName": report }),
    )?;
    let source = CLICKS.replace("REPORT", &report);
    let script = json!({ "source": source, "worldName": report, "runImmediately": true });
    receiver.call("Page.addScriptToEvaluateOnNewDocument", script)?;
    // Browsers draw 60 times a second at most.
    let every = options
        .max_fps
        .map_or(1, |f| (60.0 / f).round().max(1.0) as u32);
    let begin = sender.send(
        "Page.startScreencast",
        json!({ "format": "png", "everyNthFrame": every }),
    )?;
    receiver.wait_forever()?;

    // Full only if kine falls behind. Then the browser waits for the receipts and skips pictures.
    let (to_here, messages) = sync_channel(32);
    std::thread::spawn({
        let to_here = to_here.clone();
        move || {
            let _ = stop.read(&mut [0]);
            let _ = to_here.send(Message::Stop);
        }
    });
    let reader = std::thread::spawn({
        let sender = sender.clone();
        move || {
            loop {
                let message = match receiver.next() {
                    Ok(message) => message,
                    Err(why) => {
                        let _ = to_here.send(Message::Closed(format!("{why:#}")));
                        return;
                    }
                };
                if message["method"] == "Page.screencastFrame" {
                    let receipt = json!({ "sessionId": message["params"]["sessionId"] });
                    let _ = sender.send("Page.screencastFrameAck", receipt);
                }
                if to_here.send(Message::Browser(message)).is_err() {
                    return;
                }
            }
        }
    });

    let mut recording = Recording {
        sender: &sender,
        report,
        state: None,
        started_at: 0.0,
        asked: HashMap::new(),
        half: HashMap::new(),
        pages: vec![],
        clicks: vec![],
        presses: vec![],
        pointer: Pointer::default(),
        visits: vec![],
        scale: 1.0,
    };
    let began = Instant::now();
    let settle = Duration::from_secs_f64(SETTLE_SECONDS);
    let mut started = began;
    let mut last_change = began;
    // When it last showed something new, which a blinking caret doesn't.
    let mut last_new = began;
    let mut changed_at = 0.0;
    let mut newest = 0.0;
    let mut unsettled = false;
    let mut stills = 0;
    let mut changes = vec![];
    let failure = loop {
        let now = Instant::now();
        let first_by = began + Duration::from_secs(10);
        if recording.state.is_none() && now >= first_by {
            break Some("the page sent no picture for 10 seconds".into());
        }
        let end = options
            .seconds
            .map(|s| started + Duration::from_secs_f64(s));
        if recording.state.is_some()
            && (end.is_some_and(|e| now >= e)
                || options.quiet_by(last_new).is_some_and(|q| now >= q))
        {
            break None;
        }
        let mut behind = false;
        if let Some((canvas, _, film)) = &mut recording.state {
            behind = film.behind();
            if unsettled && now >= last_change + settle {
                unsettled = false;
                if stills < options.max_stills {
                    stills += 1;
                    film.still(changed_at, canvas);
                    recording.look(changed_at)?;
                }
            }
        }
        let wake = [
            end,
            options.quiet_by(last_new),
            unsettled.then_some(last_change + settle),
            behind.then_some(now + Duration::from_millis(5)),
            recording.state.is_none().then_some(first_by),
        ]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(now + Duration::from_secs(3600));
        let message = match messages.recv_timeout(wake.saturating_duration_since(now)) {
            Ok(Message::Browser(message)) => message,
            Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => break None,
            Ok(Message::Closed(why)) => break Some(why),
            Err(RecvTimeoutError::Timeout) => continue,
        };
        if message["id"] == begin
            && let Some(why) = message["error"]["message"].as_str()
        {
            break Some(format!("the browser can't show this page: {why}"));
        }
        if message["method"] != "Page.screencastFrame" {
            if let Some(why) = recording.hear(&message) {
                break Some(why);
            }
            continue;
        }
        let picture = Picture::read(&message["params"])?;
        let Some((canvas, analyzer, film)) = &mut recording.state else {
            let (width, height) = (picture.width, picture.height);
            let (canvas, analyzer) = Canvas::start(width, height, picture.source(), |_, _| {});
            let mut film = Film::create(folder, width, height, 60.0)?;
            film.frame(0.0, &canvas, &[whole(width, height)])?;
            recording.scale = width as f64 / picture.points;
            recording.started_at = picture.at;
            newest = picture.at;
            recording.state = Some((canvas, analyzer, film));
            recording.look(0.0)?;
            started = Instant::now();
            last_change = started;
            last_new = started;
            ready()?;
            continue;
        };
        if (picture.width, picture.height) != (canvas.width, canvas.height) {
            break Some("the page changed its size".into());
        }
        // The browser compresses several pictures at once, so one can arrive after its successor. It
        // shows what is already over, and would look like a flicker.
        if picture.at < newest {
            continue;
        }
        newest = picture.at;
        changes.clear();
        let all = whole(canvas.width, canvas.height);
        canvas.absorb(all, picture.source(), analyzer, &mut changes, |_, _| {});
        if !changes.is_empty() {
            changed_at = (picture.at - recording.started_at).max(changed_at + NEXT);
            let new = analyzer.push(changed_at, &changes);
            let tiles: Vec<Rect> = changes.iter().map(|c| analyzer.tile_rect(c.tile)).collect();
            film.frame(changed_at, canvas, &tiles)?;
            last_change = Instant::now();
            if new {
                last_new = last_change;
            }
            unsettled = true;
        }
    };
    let Some(seconds) = recording
        .state
        .is_some()
        .then(|| (unix_time() - recording.started_at).max(changed_at))
    else {
        bail!(
            "{}",
            failure.unwrap_or_else(|| "stopped before the first picture".into())
        );
    };
    if let Some(why) = &failure {
        eprintln!("kine: the recording ended early: {why}");
    } else {
        let _ = sender.send("Page.stopScreencast", json!({}));
        if unsettled {
            recording.look(changed_at)?;
        }
        let limit = Instant::now() + LAST_PAGE;
        while !recording.asked.is_empty()
            && let Ok(message) =
                messages.recv_timeout(limit.saturating_duration_since(Instant::now()))
        {
            if let Message::Browser(message) = message {
                recording.hear(&message);
            }
        }
    }
    sender.close();
    drop(messages);
    let _ = reader.join();
    recording.finish(seconds, failure)
}

fn whole(w: usize, h: usize) -> Rect {
    Rect { x: 0, y: 0, w, h }
}

/// The two halves of a page's text.
#[derive(Clone, Copy, PartialEq)]
enum Half {
    Layout,
    Tree,
}

struct Recording<'a> {
    sender: &'a Sender,
    /// What a click calls.
    report: String,
    state: Option<(Canvas, Analyzer, Film)>,
    started_at: f64,
    /// Requests under way, by number: which half of the page, and for which moment.
    asked: HashMap<u64, (Half, f64)>,
    /// The half that came first, by the bits of its moment.
    half: HashMap<u64, (Half, Value)>,
    pages: Vec<Snapshot>,
    clicks: Vec<Click>,
    presses: Vec<Press>,
    pointer: Pointer,
    visits: Vec<Visit>,
    scale: f64,
}

impl Recording<'_> {
    /// Asks for the text of the page as it is now. The recording goes on meanwhile.
    fn look(&mut self, at: f64) -> Result<()> {
        for (half, method, params) in [
            (
                Half::Layout,
                "DOMSnapshot.captureSnapshot",
                json!({ "computedStyles": [] }),
            ),
            (Half::Tree, "Accessibility.getFullAXTree", json!({})),
        ] {
            let id = self.sender.send(method, params)?;
            self.asked.insert(id, (half, at));
        }
        Ok(())
    }

    /// Takes an answer or an event that is not a picture. Returns why the recording must end.
    fn hear(&mut self, message: &Value) -> Option<String> {
        if let Some(asked) = message["id"].as_u64().and_then(|id| self.asked.remove(&id)) {
            self.take(asked, &message["result"]);
            return None;
        }
        let params = &message["params"];
        match message["method"].as_str()? {
            "Runtime.bindingCalled" if params["name"] == self.report => {
                let told: Value = serde_json::from_str(params["payload"].as_str()?).ok()?;
                if self.state.is_some() {
                    self.click(&told["click"]);
                    self.press(&told["press"]);
                    if let Some(at) = told["move"].as_f64() {
                        self.pointer.moved(at - self.started_at);
                    }
                }
            }
            "Page.frameNavigated" if params["frame"]["parentId"].is_null() => {
                self.visit(&params["frame"]["url"]);
            }
            "Page.navigatedWithinDocument" => self.visit(&params["url"]),
            "Page.screencastVisibilityChanged" if params["visible"] == false => {
                return Some("the page went to the background".into());
            }
            "Inspector.targetCrashed" => return Some("the page crashed".into()),
            "Inspector.detached" | "Target.detachedFromTarget"
                if params["sessionId"].is_null()
                    || params["sessionId"].as_str() == self.sender.page.get().map(|p| &**p) =>
            {
                return Some("the page was closed".into());
            }
            _ => {}
        }
        None
    }

    fn click(&mut self, told: &Value) -> Option<()> {
        let [at, x, y, button]: [f64; 4] = serde_json::from_value(told.clone()).ok()?;
        let at = at - self.started_at;
        (at >= 0.0).then(|| {
            self.pointer.pressed(at);
            self.clicks.push(Click {
                at,
                x: x * self.scale,
                y: y * self.scale,
                right: button == 2.0,
                on: None,
            });
        })
    }

    /// Comes a moment after the button was released.
    fn press(&mut self, told: &Value) -> Option<()> {
        let [down, released, undone]: [Option<f64>; 3] =
            serde_json::from_value(told.clone()).ok()?;
        let since = |at: f64| at - self.started_at;
        let down = since(down?);
        let click = self.clicks.iter().find(|c| c.at == down)?;
        self.presses.push(Press {
            down,
            released: since(released?),
            undone: undone.map(since),
            x: click.x,
            y: click.y,
        });
        Some(())
    }

    fn visit(&mut self, url: &Value) {
        if self.state.is_some()
            && let Some(url) = url.as_str()
            && self.visits.last().is_none_or(|v| v.url != url)
        {
            self.visits.push(Visit {
                at: (unix_time() - self.started_at).max(0.0),
                url: url.to_owned(),
            });
        }
    }

    fn take(&mut self, (half, at): (Half, f64), answer: &Value) {
        let Some((other, first)) = self.half.remove(&at.to_bits()) else {
            self.half.insert(at.to_bits(), (half, answer.clone()));
            return;
        };
        let (layout, tree) = if other == Half::Layout {
            (&first, answer)
        } else {
            (answer, &first)
        };
        // An answer without a page came from one that was just going away.
        if let Some((canvas, ..)) = &self.state
            && layout["documents"][0].is_object()
        {
            let page = Snapshot::new(at, layout, tree, self.scale, canvas.width, canvas.height);
            self.pages.push(page);
        }
    }

    fn finish(self, seconds: f64, ended_early: Option<String>) -> Result<(Recorded, Pages)> {
        let (canvas, analyzer, film) = self.state.context("nothing was recorded")?;
        let filmed = film.finish(seconds)?;
        let clicks = self.clicks.into_iter().map(|c| Click {
            on: page::clicked(&self.pages, c.at, c.x, c.y),
            ..c
        });
        let recorded = Recorded {
            clicks: clicks.collect(),
            analyzer,
            pointer: self.pointer,
            started_at: self.started_at,
            seconds,
            scale: self.scale,
            displays: vec![],
            visits: self.visits,
            microphone_off: vec![],
            ended_early,
            width: canvas.width,
            height: canvas.height,
            filmed,
        };
        let pages = Pages {
            list: self.pages,
            presses: self.presses,
        };
        Ok((recorded, pages))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pressed_look_is_told_from_a_flicker() {
        let press = |undone| Press {
            down: 1.0,
            released: 1.06,
            undone,
            x: 100.0,
            y: 60.0,
        };
        let flicker = |at, seconds, x| Flicker {
            at,
            seconds,
            area: Rect {
                x,
                y: 48,
                w: 64,
                h: 32,
            },
            on: None,
        };
        let only_pressed = |undone, f| press(undone).explains(&f, &[]);
        assert!(only_pressed(None, flicker(1.03, 0.1, 64)));
        // Before, too late, or somewhere else.
        assert!(!only_pressed(None, flicker(0.98, 0.1, 64)));
        assert!(!only_pressed(None, flicker(1.2, 0.02, 64)));
        assert!(!only_pressed(None, flicker(1.03, 0.1, 320)));
        // The page changed the button and changed it back, during this flicker or only after it.
        assert!(!only_pressed(Some(1.1), flicker(1.03, 0.1, 64)));
        assert!(only_pressed(Some(1.2), flicker(1.03, 0.1, 64)));
    }
}
