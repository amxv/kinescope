//! Records X11 displays, also virtual ones, and encodes in software.
mod capture;
mod encode;
mod mp4;

use crate::analyze::Rect;
use crate::canvas::Canvas;
use crate::clip::{Filmed, Options, Recorded, unix_time};
use crate::picture::Picture;
use anyhow::{Context, Result, anyhow, bail, ensure};
use openh264::formats::YUVSource;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::thread::JoinHandle;

/// Writes the video and the stills on another thread, so that a recorder never waits for them.
pub struct Film {
    sender: SyncSender<capture::Message>,
    waiting: Arc<AtomicUsize>,
    worker: JoinHandle<Result<(Filmed, mp4::Writer)>>,
}

impl Film {
    pub fn create(folder: &Path, width: usize, height: usize, max_fps: f64) -> Result<Self> {
        let video = encode::Video::create(folder, width, height, max_fps)?;
        let waiting = Arc::new(AtomicUsize::new(0));
        let (sender, receiver) = sync_channel(64);
        let worker = std::thread::Builder::new().name("encode".into()).spawn({
            let (folder, waiting) = (folder.to_owned(), waiting.clone());
            move || {
                video.run(&folder, receiver, || {
                    waiting.fetch_sub(1, Ordering::Relaxed) > 5
                })
            }
        })?;
        Ok(Self {
            sender,
            waiting,
            worker,
        })
    }

    /// Returns false if the encoder is gone. `finish` tells why.
    fn send(&self, message: capture::Message) -> bool {
        if matches!(message, capture::Message::Update(_)) {
            self.waiting.fetch_add(1, Ordering::Relaxed);
        }
        self.sender.send(message).is_ok()
    }

    /// Adds the picture of which these tiles are new.
    pub fn frame(&mut self, at: f64, canvas: &Canvas, tiles: &[Rect]) -> Result<()> {
        let mut pixels = Vec::with_capacity(tiles.iter().map(|t| t.w * t.h * 4).sum());
        for t in tiles {
            for y in t.y..t.y + t.h {
                pixels.extend_from_slice(&canvas.pixels[(y * canvas.width + t.x) * 4..][..t.w * 4]);
            }
        }
        let tiles = tiles.to_vec();
        let update = capture::Update { at, tiles, pixels };
        ensure!(
            self.send(capture::Message::Update(update)),
            "the video could not be written"
        );
        Ok(())
    }

    pub fn still(&mut self, at: f64, canvas: &Canvas) {
        let pixels = canvas.pixels.clone();
        self.send(capture::Message::Still { at, pixels });
    }

    /// Whether a frame waits that must be offered again. The thread sees to that here.
    pub fn behind(&mut self) -> bool {
        false
    }

    pub fn finish(self, seconds: f64) -> Result<Filmed> {
        drop(self.sender);
        let ended = self.worker.join();
        let (filmed, writer) = ended.map_err(|_| anyhow!("the encoder crashed"))??;
        writer.finish(seconds)?;
        Ok(filmed)
    }
}

pub fn record(
    options: &Options,
    folder: &Path,
    stop: UnixStream,
    mut ready: impl FnMut() -> Result<()>,
) -> Result<Recorded> {
    if !options.audio.is_empty() {
        bail!("recording audio works only on a Mac so far");
    }
    if options.follow {
        bail!("following the pointer to another display works only on a Mac");
    }
    if options.exclude.is_some() {
        bail!("windows can be left out only on a Mac");
    }
    let screen = capture::Screen::open(options.display.as_deref())?;
    let (width, height) = (screen.width, screen.height);
    let max_fps = options.max_fps.unwrap_or(capture::MAX_FPS);
    let film = Film::create(folder, width, height, max_fps)?;
    let mut started_at = 0.0;
    let captured = screen.run(
        options,
        stop.as_raw_fd(),
        || {
            started_at = unix_time();
            ready()
        },
        |message| film.send(message),
    );
    let (analyzer, pointer, seconds) = captured?;
    let filmed = film.finish(seconds)?;
    Ok(Recorded {
        analyzer,
        pointer,
        started_at,
        seconds,
        scale: 1.0,
        displays: vec![],
        width,
        height,
        filmed,
        clicks: vec![],
        visits: vec![],
        microphone_off: vec![],
        ended_early: None,
    })
}

pub fn frame(video: &Path, at: f64) -> Result<Picture> {
    let units = mp4::read(video)?;
    let mut decoder = openh264::decoder::Decoder::new()?;
    let mut found = None;
    for unit in units.iter().take_while(|u| u.seconds <= at + 0.0005) {
        if let Some(picture) = decoder.decode(&unit.annex_b)? {
            let (width, height) = picture.dimensions();
            let mut rgb = vec![0; width * height * 3];
            picture.write_rgb8(&mut rgb);
            found = Some(Picture { width, height, rgb });
        }
    }
    found.context("the clip has no frame at that time")
}

/// Has the system send the usual stop signal when the program that started kine ends.
pub fn stop_with_parent(_: UnixStream) {
    unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) };
}

pub fn displays() -> Result<Vec<(String, String)>> {
    let mut out = vec![];
    for entry in std::fs::read_dir("/tmp/.X11-unix")
        .into_iter()
        .flatten()
        .flatten()
    {
        if let Some(n) = entry.file_name().to_str().and_then(|n| n.strip_prefix('X')) {
            let id = format!(":{n}");
            let about = capture::Screen::open(Some(&id)).map_or_else(
                |e| format!("not available: {e:#}"),
                |s| format!("{}x{}", s.width, s.height),
            );
            out.push((id, about));
        }
    }
    Ok(out)
}
