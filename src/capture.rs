//! Sleeps until the X server reports a change, then copies only what changed.
use crate::analyze::{Analyzer, Change, Rect, SETTLE_SECONDS, TILE};
use anyhow::{Context, Result, bail};
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::damage::{ConnectionExt as _, ReportLevel};
use x11rb::protocol::shm::ConnectionExt as _;
use x11rb::protocol::xfixes::ConnectionExt as _;
use x11rb::protocol::xproto::{ImageFormat, ImageOrder};
use x11rb::rust_connection::RustConnection;

/// Changed tiles and their pixels (BGRX, tile after tile, rows packed).
pub struct Update {
    pub at: f64,
    pub tiles: Vec<Rect>,
    pub pixels: Vec<u8>,
}

pub enum Message {
    Update(Update),
    /// The screen after it settled, as BGRX.
    Still { at: f64, pixels: Vec<u8> },
}

pub struct Limits {
    pub seconds: Option<f64>,
    pub until_still: Option<f64>,
    pub max_fps: f64,
    pub max_stills: usize,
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
            Ok(Self { id, ptr: ptr.cast(), len })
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
    canvas: Vec<u8>,
    damage: u32,
    region: u32,
}

impl Screen {
    pub fn open(display: Option<&str>) -> Result<Self> {
        let (conn, number) = x11rb::connect(display).context("cannot open the X display")?;
        let screen = &conn.setup().roots[number];
        let root = screen.root;
        // H.264 needs even sizes.
        let (width, height) = (screen.width_in_pixels as usize & !1, screen.height_in_pixels as usize & !1);
        let bits = conn.setup().pixmap_formats.iter().find(|f| f.depth == screen.root_depth).map(|f| f.bits_per_pixel);
        if bits != Some(32) || conn.setup().image_byte_order != ImageOrder::LSB_FIRST {
            bail!("this display's pixel format is not supported, use a 24-bit display");
        }
        conn.damage_query_version(1, 1)?.reply().context("the display has no DAMAGE extension")?;
        conn.xfixes_query_version(5, 0)?.reply().context("the display has no XFIXES extension")?;
        let shm = Shm::new(&conn, width * height * 4)?;
        let (damage, region) = (conn.generate_id()?, conn.generate_id()?);
        conn.xfixes_create_region(region, &[])?;
        conn.damage_create(damage, root, ReportLevel::NON_EMPTY)?;
        conn.flush()?;
        Ok(Self { conn, root, width, height, shm, canvas: vec![0; width * height * 4], damage, region })
    }

    fn grab(&self, r: Rect) -> Result<()> {
        self.conn.shm_get_image(self.root, r.x as i16, r.y as i16, r.w as u16, r.h as u16, !0,
            ImageFormat::Z_PIXMAP.into(), self.shm.id, 0)?.reply()
            .context("cannot read the screen; was the display resized?")?;
        Ok(())
    }

    /// Takes the reported damage and returns it as rectangles on tile boundaries.
    fn take_damage(&self) -> Result<Vec<Rect>> {
        self.conn.damage_subtract(self.damage, x11rb::NONE, self.region)?;
        let parts = self.conn.xfixes_fetch_region(self.region)?.reply()?.rectangles;
        let mut out: Vec<Rect> = vec![];
        for r in parts {
            let x0 = (r.x.max(0) as usize).min(self.width) / TILE * TILE;
            let y0 = (r.y.max(0) as usize).min(self.height) / TILE * TILE;
            let x1 = (r.x as isize + r.width as isize).clamp(0, self.width as isize) as usize;
            let y1 = (r.y as isize + r.height as isize).clamp(0, self.height as isize) as usize;
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            let (x1, y1) = (x1.next_multiple_of(TILE).min(self.width), y1.next_multiple_of(TILE).min(self.height));
            out.push(Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 });
        }
        // Rounding to tiles makes neighbours overlap. Merge while it does not add much area.
        let mut i = 0;
        while i < out.len() {
            let mut j = i + 1;
            while j < out.len() {
                let u = out[i].union(out[j]);
                if u.w * u.h <= (out[i].w * out[i].h + out[j].w * out[j].h) * 5 / 4 || out.len() > 16 {
                    out[i] = u;
                    out.swap_remove(j);
                    j = i + 1;
                } else {
                    j += 1;
                }
            }
            i += 1;
        }
        Ok(out)
    }

    fn absorb(&mut self, r: Rect, analyzer: &Analyzer, update: &mut Update, changes: &mut Vec<Change>) {
        let stride = self.width * 4;
        let columns = self.width.div_ceil(TILE);
        let source = self.shm.bytes();
        for ty in (0..r.h).step_by(TILE) {
            for tx in (0..r.w).step_by(TILE) {
                let (w, h) = (TILE.min(r.w - tx) * 4, TILE.min(r.h - ty));
                let from = |row: usize| (ty + row) * r.w * 4 + tx * 4;
                let to = |row: usize| (r.y + ty + row) * stride + (r.x + tx) * 4;
                if (0..h).all(|i| source[from(i)..from(i) + w] == self.canvas[to(i)..to(i) + w]) {
                    continue;
                }
                let mut hash = 0u64;
                for i in 0..h {
                    let row = &source[from(i)..from(i) + w];
                    self.canvas[to(i)..to(i) + w].copy_from_slice(row);
                    update.pixels.extend_from_slice(row);
                    hash = hash_row(hash, row);
                }
                let tile = (r.y + ty) / TILE * columns + (r.x + tx) / TILE;
                update.tiles.push(Rect { x: r.x + tx, y: r.y + ty, w: w / 4, h });
                changes.push(Change { tile, before: analyzer.hash(tile), after: hash });
            }
        }
    }

    /// Runs until a limit or a signal ends it. `send` returns false when the receiver is gone.
    pub fn run(mut self, limits: &Limits, stop: i32, mut ready: impl FnMut() -> Result<()>,
               mut send: impl FnMut(Message) -> bool) -> Result<(Analyzer, f64)> {
        let full = Rect { x: 0, y: 0, w: self.width, h: self.height };
        let tiles = self.width.div_ceil(TILE) * self.height.div_ceil(TILE);
        // An impossible hash, so the first frame counts as new everywhere.
        let blank = Analyzer::new(self.width, self.height, vec![u64::MAX; tiles]);
        self.take_damage()?;
        self.grab(full)?;
        self.canvas.iter_mut().zip(self.shm.bytes()).for_each(|(c, s)| *c = !s);
        let start = Instant::now();
        let mut first = Update { at: 0.0, tiles: vec![], pixels: Vec::with_capacity(self.canvas.len()) };
        let mut changes = vec![];
        self.absorb(full, &blank, &mut first, &mut changes);
        let mut hashes = vec![0; tiles];
        changes.iter().for_each(|c| hashes[c.tile] = c.after);
        let mut analyzer = Analyzer::new(self.width, self.height, hashes);
        send(Message::Update(first));
        ready()?;

        let gap = Duration::from_secs_f64(1.0 / limits.max_fps);
        let settle = Duration::from_secs_f64(SETTLE_SECONDS);
        let end = limits.seconds.map(|s| start + Duration::from_secs_f64(s));
        let quiet = limits.until_still.map(Duration::from_secs_f64);
        let mut last_grab: Option<Instant> = None;
        let mut last_change = start;
        let mut unsettled = false;
        let mut stills = 0;
        let mut dirty = false;
        loop {
            while self.conn.poll_for_event()?.is_some() {
                dirty = true;
            }
            let now = Instant::now();
            if end.is_some_and(|e| now >= e) || quiet.is_some_and(|q| now >= last_change + q) {
                break;
            }
            let due = last_grab.map_or(now, |t| t + gap);
            if dirty && now >= due {
                dirty = false;
                last_grab = Some(now);
                let mut update = Update { at: (now - start).as_secs_f64(), tiles: vec![], pixels: vec![] };
                changes.clear();
                for r in self.take_damage()? {
                    self.grab(r)?;
                    self.absorb(r, &analyzer, &mut update, &mut changes);
                }
                if !changes.is_empty() {
                    analyzer.push(update.at, &changes);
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
                    send(Message::Still { at: (last_change - start).as_secs_f64(), pixels: self.canvas.clone() });
                }
            }
            let wake = [
                end,
                quiet.map(|q| last_change + q),
                dirty.then_some(due),
                unsettled.then_some(last_change + settle),
            ].into_iter().flatten().min();
            self.conn.flush()?;
            if wait(self.conn.stream().as_raw_fd(), stop, wake)? {
                break;
            }
        }
        Ok((analyzer, start.elapsed().as_secs_f64()))
    }
}

/// Sleeps until the server writes, a signal arrives (true) or `wake` has come.
fn wait(server: i32, stop: i32, wake: Option<Instant>) -> Result<bool> {
    let mut fds = [server, stop].map(|fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 });
    let left = wake.map(|w| w.saturating_duration_since(Instant::now()));
    let time = left.map(|d| libc::timespec { tv_sec: d.as_secs() as _, tv_nsec: d.subsec_nanos() as _ });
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

fn hash_row(mut hash: u64, row: &[u8]) -> u64 {
    for part in row.chunks_exact(8) {
        let word = u64::from_le_bytes(part.try_into().unwrap());
        hash = (hash.rotate_left(5) ^ word).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
    hash
}
