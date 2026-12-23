//! Records X11 displays, also virtual ones, and encodes in software.
mod capture;
mod encode;
mod mp4;

use crate::clip::{Options, Recorded, unix_time};
use crate::picture::Picture;
use anyhow::{Context, Result, anyhow, bail};
use openh264::formats::YUVSource;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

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
    let video = encode::Video::create(
        folder,
        width,
        height,
        options.max_fps.unwrap_or(capture::MAX_FPS),
    )?;
    let waiting = Arc::new(AtomicUsize::new(0));
    let (sender, receiver) = std::sync::mpsc::sync_channel(64);
    let worker = std::thread::Builder::new().name("encode".into()).spawn({
        let (folder, waiting) = (folder.to_owned(), waiting.clone());
        move || {
            video.run(&folder, receiver, || {
                waiting.fetch_sub(1, Ordering::Relaxed) > 5
            })
        }
    })?;
    let mut started_at = 0.0;
    let captured = screen.run(
        options,
        stop.as_raw_fd(),
        || {
            started_at = unix_time();
            ready()
        },
        |message| {
            if matches!(message, capture::Message::Update(_)) {
                waiting.fetch_add(1, Ordering::Relaxed);
            }
            sender.send(message).is_ok()
        },
    );
    drop(sender);
    let encoded = worker.join().map_err(|_| anyhow!("the encoder crashed"))?;
    let ((analyzer, seconds), (encoded, writer)) = (captured?, encoded?);
    writer.finish(seconds)?;
    Ok(Recorded {
        analyzer,
        started_at,
        seconds,
        scale: 1.0,
        displays: vec![],
        width,
        height,
        frames: encoded.frames,
        merged: encoded.merged,
        stills: encoded.stills,
        clicks: vec![],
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
