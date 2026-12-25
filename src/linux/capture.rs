//! Sleeps until the X server reports a change, then copies only what changed.
use crate::analyze::{Analyzer, Rect, SETTLE_SECONDS};
use crate::canvas::{Canvas, Pixels, merge};
use crate::clip::Options;
use crate::pointer::Pointer;
use anyhow::{Context, Result, bail};
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::damage::{ConnectionExt as _, ReportLevel};
use x11rb::protocol::shm::ConnectionExt as _;
use x11rb::protocol::xfixes::ConnectionExt as _;
use x11rb::protocol::xinput::{ConnectionExt as _, Device, EventMask, XIEventMask};
use x11rb::protocol::xproto::{ImageFormat, ImageOrder};
use x11rb::rust_connection::RustConnection;

/// Virtual displays have no rate of their own.
pub const MAX_FPS: f64 = 60.0;

/// Changed tiles and their pixels (BGRX, tile after tile, rows packed).
pub struct Update {
    pub at: f64,
    pub tiles: Vec<Rect>,
    pub pixels: Vec<u8>,
}

impl Update {
    fn push(&mut self, tile: Rect, row: &[u8]) {
        if self.tiles.last() != Some(&tile) {
            self.tiles.push(tile);
        }
        self.pixels.extend_from_slice(row);
    }
}

pub enum Message {
    Update(Update),
    /// The screen after it settled, as BGRX.
    Still {
        at: f64,
        pixels: Vec<u8>,
    },
}

struct Shm {
    id: u32,
    ptr: *mut u8,
    len: usize,
}

impl Shm {
    fn new(conn: &RustConnection, len: usize) -> Result<Self> {
        unsafe {
            let handle = libc::shmget(libc::IPC_PRIVATE, len, libc::IPC_CREAT | 0o600);
            if handle < 0 {
                bail!("no shared memory: {}", std::io::Error::last_os_error());
            }
            let ptr = libc::shmat(handle, std::ptr::null(), 0);
            if ptr as isize == -1 {
                libc::shmctl(handle, libc::IPC_RMID, std::ptr::null_mut());
                bail!("no shared memory: {}", std::io::Error::last_os_error());
            }
            let id = conn.generate_id()?;
            let attached = conn.shm_attach(id, handle as u32, false)?.check();
            // The segment goes away with its last user, also after a crash.
            libc::shmctl(handle, libc::IPC_RMID, std::ptr::null_mut());
            attached.context("the X server cannot share memory with kine")?;
            Ok(Self {
                id,
                ptr: ptr.cast(),
                len,
            })
        }
    }

    fn bytes(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
    }
}

impl Drop for Shm {
    fn drop(&mut self) {
        unsafe { libc::shmdt(self.ptr.cast()) };
    }
}

pub struct Screen {
    conn: RustConnection,
    root: u32,
    pub width: usize,
    pub height: usize,
    shm: Shm,
    damage: u32,
    region: u32,
}

impl Screen {
    pub fn open(display: Option<&str>) -> Result<Self> {
        let (conn, number) = x11rb::connect(display).context("cannot open the X display")?;
        let screen = &conn.setup().roots[number];
        let root = screen.root;
        // H.264 needs even sizes.
        let (width, height) = (
            screen.width_in_pixels as usize & !1,
            screen.height_in_pixels as usize & !1,
        );
        let bits = conn
            .setup()
            .pixmap_formats
            .iter()
            .find(|f| f.depth == screen.root_depth)
            .map(|f| f.bits_per_pixel);
        if bits != Some(32) || conn.setup().image_byte_order != ImageOrder::LSB_FIRST {
            bail!("this display's pixel format is not supported, use a 24-bit display");
        }
        conn.damage_query_version(1, 1)?
            .reply()
            .context("the display has no DAMAGE extension")?;
        conn.xfixes_query_version(5, 0)?
            .reply()
            .context("the display has no XFIXES extension")?;
        let shm = Shm::new(&conn, width * height * 4)?;
        let (damage, region) = (conn.generate_id()?, conn.generate_id()?);
        conn.xfixes_create_region(region, &[])?;
        conn.damage_create(damage, root, ReportLevel::NON_EMPTY)?;
        // A server without this extension answers with an error, and then nobody knows of the pointer.
        if conn.xinput_xi_query_version(2, 2)?.reply().is_ok() {
            let mask = EventMask {
                deviceid: Device::ALL_MASTER.into(),
                mask: vec![XIEventMask::RAW_MOTION | XIEventMask::RAW_BUTTON_PRESS],
            };
            conn.xinput_xi_select_events(root, &[mask])?.check()?;
        }
        conn.flush()?;
        Ok(Self {
            conn,
            root,
            width,
            height,
            shm,
            damage,
            region,
        })
    }

    fn grab(&self, r: Rect) -> Result<()> {
        self.conn
            .shm_get_image(
                self.root,
                r.x as i16,
                r.y as i16,
                r.w as u16,
                r.h as u16,
                !0,
                ImageFormat::Z_PIXMAP.into(),
                self.shm.id,
                0,
            )?
            .reply()
            .context("cannot read the screen; was the display resized?")?;
        Ok(())
    }

    /// Takes the reported damage as rectangles that fit the canvas' tiles.
    fn take_damage(&self, canvas: &Canvas) -> Result<Vec<Rect>> {
        self.conn
            .damage_subtract(self.damage, x11rb::NONE, self.region)?;
        let parts = self
            .conn
            .xfixes_fetch_region(self.region)?
            .reply()?
            .rectangles;
        let mut out: Vec<Rect> = parts
            .iter()
            .filter_map(|r| {
                canvas.tiles(r.x.into(), r.y.into(), r.width as isize, r.height as isize)
            })
            .collect();
        merge(&mut out);
        Ok(out)
    }

    /// Runs until a limit or a signal ends it. `send` returns false when the receiver is gone.
    pub fn run(
        self,
        limits: &Options,
        stop: i32,
        mut ready: impl FnMut() -> Result<()>,
        mut send: impl FnMut(Message) -> bool,
    ) -> Result<(Analyzer, Pointer, f64)> {
        let full = Rect {
            x: 0,
            y: 0,
            w: self.width,
            h: self.height,
        };
        self.conn
            .damage_subtract(self.damage, x11rb::NONE, x11rb::NONE)?;
        self.grab(full)?;
        let start = Instant::now();
        let mut first = Update {
            at: 0.0,
            tiles: vec![],
            pixels: Vec::with_capacity(self.shm.len),
        };
        let source = Pixels {
            data: self.shm.bytes(),
            stride: self.width * 4,
            x: 0,
            y: 0,
        };
        let (mut canvas, mut analyzer) =
            Canvas::start(self.width, self.height, source, |r, row| first.push(r, row));
        let mut changes = vec![];
        send(Message::Update(first));
        ready()?;

        let gap = Duration::from_secs_f64(1.0 / limits.max_fps.unwrap_or(MAX_FPS));
        let settle = Duration::from_secs_f64(SETTLE_SECONDS);
        let end = limits.seconds.map(|s| start + Duration::from_secs_f64(s));
        let mut last_grab: Option<Instant> = None;
        let mut last_change = start;
        // When it last showed something new, which a blinking caret doesn't.
        let mut last_new = start;
        let mut unsettled = false;
        let mut stills = 0;
        let mut dirty = false;
        let mut pointer = Pointer::default();
        loop {
            while let Some(event) = self.conn.poll_for_event()? {
                let at = start.elapsed().as_secs_f64();
                match event {
                    Event::XinputRawMotion(_) => pointer.moved(at),
                    Event::XinputRawButtonPress(_) => pointer.pressed(at),
                    _ => dirty = true,
                }
            }
            let now = Instant::now();
            if end.is_some_and(|e| now >= e) || limits.quiet_by(last_new).is_some_and(|q| now >= q)
            {
                break;
            }
            let due = last_grab.map_or(now, |t| t + gap);
            if dirty && now >= due {
                dirty = false;
                last_grab = Some(now);
                let mut update = Update {
                    at: (now - start).as_secs_f64(),
                    tiles: vec![],
                    pixels: vec![],
                };
                changes.clear();
                for r in self.take_damage(&canvas)? {
                    self.grab(r)?;
                    let source = Pixels {
                        data: self.shm.bytes(),
                        stride: r.w * 4,
                        x: r.x,
                        y: r.y,
                    };
                    canvas.absorb(r, source, &analyzer, &mut changes, |r, row| {
                        update.push(r, row)
                    });
                }
                if !changes.is_empty() {
                    if analyzer.push(update.at, &changes) {
                        last_new = now;
                    }
                    last_change = now;
                    unsettled = true;
                    if !send(Message::Update(update)) {
                        break;
                    }
                }
                continue;
            }
            if unsettled && now >= last_change + settle {
                unsettled = false;
                if stills < limits.max_stills {
                    stills += 1;
                    send(Message::Still {
                        at: (last_change - start).as_secs_f64(),
                        pixels: canvas.pixels.clone(),
                    });
                }
            }
            let wake = [
                end,
                limits.quiet_by(last_new),
                dirty.then_some(due),
                unsettled.then_some(last_change + settle),
            ]
            .into_iter()
            .flatten()
            .min();
            self.conn.flush()?;
            if wait(self.conn.stream().as_raw_fd(), stop, wake)? {
                break;
            }
        }
        Ok((analyzer, pointer, start.elapsed().as_secs_f64()))
    }
}

/// Sleeps until the server writes, a signal arrives (true) or `wake` has come.
fn wait(server: i32, stop: i32, wake: Option<Instant>) -> Result<bool> {
    let mut fds = [server, stop].map(|fd| libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    });
    let left = wake.map(|w| w.saturating_duration_since(Instant::now()));
    let time = left.map(|d| libc::timespec {
        tv_sec: d.as_secs() as _,
        tv_nsec: d.subsec_nanos() as _,
    });
    let time = time.as_ref().map_or(std::ptr::null(), std::ptr::from_ref);
    let got = unsafe { libc::ppoll(fds.as_mut_ptr(), 2, time, std::ptr::null()) };
    if got < 0 {
        let error = std::io::Error::last_os_error();
        if error.kind() != std::io::ErrorKind::Interrupted {
            return Err(error.into());
        }
    }
    Ok(got > 0 && fds[1].revents != 0)
}
