//! Records Mac displays with ScreenCaptureKit. The system tells which parts of a frame
//! are new and the video encoder is hardware, so the processor only compares tiles.
mod clicks;
mod guard;
mod movie;
mod stream;

use crate::analyze::{Rect, SETTLE_SECONDS};
use crate::canvas::{Canvas, Pixels, merge};
use crate::clip::{Click, Options, Recorded, Still, unix_time};
use crate::picture::still;
use anyhow::{Context, Result, anyhow, bail};
use objc2_core_foundation::CGRect;
use objc2_core_media::CMClock;
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow,
    CVPixelBufferGetHeight, CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress,
    CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
};
use std::io::Read;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};
use stream::{Message, Sample, Stream};

pub use guard::stop_with_parent;
pub use movie::frame;

pub fn displays() -> Result<Vec<(String, String)>> {
    let list = stream::displays()?;
    Ok(list
        .iter()
        .map(|d| {
            let here = if d.has_pointer {
                ", has the pointer"
            } else {
                ""
            };
            (
                d.id.to_string(),
                format!("{}x{} at {}x{here}", d.width, d.height, d.scale),
            )
        })
        .collect())
}

pub fn record(
    options: &Options,
    folder: &Path,
    mut stop: UnixStream,
    mut ready: impl FnMut() -> Result<()>,
) -> Result<Recorded> {
    guard::check()?;
    let list = stream::displays()?;
    let display = match &options.display {
        Some(id) => list
            .iter()
            .find(|d| d.id.to_string() == *id)
            .with_context(|| format!("no display {id}, see `kine displays`"))?,
        None => list
            .iter()
            .find(|d| d.has_pointer)
            .or(list.first())
            .context("this Mac has no display")?,
    };
    let (width, height) = (display.width, display.height);
    let (sender, messages) = channel();
    std::thread::spawn({
        let sender = sender.clone();
        move || {
            let _ = stop.read(&mut [0]);
            let _ = sender.send(Message::Stop);
        }
    });
    let mut movie = movie::Movie::create(&folder.join("video.mp4"), width, height, &options.audio)?;
    let clicks_from = clicks::watch(sender.clone());
    let stream = Stream::start(display, options, sender)?;

    // Stills are compressed beside the recording, which must keep up with the screen.
    let (still_sender, still_jobs) = channel::<(f64, Vec<u8>)>();
    let still_worker = std::thread::spawn({
        let folder = folder.to_owned();
        move || -> Result<Vec<Still>> {
            still_jobs
                .iter()
                .map(|(at, pixels)| still(&folder, at, width, height, &pixels))
                .collect()
        }
    });

    let mut state = None;
    let mut started = Instant::now();
    let mut start = 0.0;
    let mut started_at = 0.0;
    let mut last_change = started;
    let mut changed_at = 0.0;
    let mut unsettled = false;
    let mut stills = 0;
    let mut clicks = vec![];
    let mut changes = vec![];
    let settle = Duration::from_secs_f64(SETTLE_SECONDS);
    let quiet = options.until_still.map(Duration::from_secs_f64);
    let failure = loop {
        let now = Instant::now();
        if state.is_none() && now >= started + Duration::from_secs(10) {
            break Some("the screen sent no picture for 10 seconds".into());
        }
        let end = options
            .seconds
            .map(|s| started + Duration::from_secs_f64(s));
        if state.is_some()
            && (end.is_some_and(|e| now >= e) || quiet.is_some_and(|q| now >= last_change + q))
        {
            break None;
        }
        if unsettled && now >= last_change + settle {
            unsettled = false;
            if let Some((canvas, _)) = &state
                && stills < options.max_stills
            {
                stills += 1;
                let canvas: &Canvas = canvas;
                let _ = still_sender.send((changed_at, canvas.pixels.clone()));
            }
        }
        movie.retry();
        let wake = [
            end,
            quiet.map(|q| last_change + q),
            unsettled.then_some(last_change + settle),
            movie.behind().then_some(now + Duration::from_millis(5)),
            state.is_none().then_some(started + Duration::from_secs(10)),
        ]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(now + Duration::from_secs(3600));
        let message = match messages.recv_timeout(wake.saturating_duration_since(now)) {
            Ok(message) => message,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break None,
        };
        match message {
            Message::Stop => break None,
            Message::Failed(why) => break Some(why),
            Message::Click { host, x, y, right } => {
                if state.is_some() && host >= start {
                    let place = |v: f64, origin: f64| (v - origin) * display.scale;
                    let (x, y) = (
                        place(x, display.frame.origin.x),
                        place(y, display.frame.origin.y),
                    );
                    if (0.0..width as f64).contains(&x) && (0.0..height as f64).contains(&y) {
                        clicks.push(Click {
                            at: host - start,
                            x,
                            y,
                            right,
                        });
                    }
                }
            }
            Message::Audio(kind, sample) => {
                if state.is_some() && seconds(&sample) >= start {
                    movie.push_audio(kind, &sample);
                }
            }
            Message::Frame { sample, dirty } => {
                let Some((canvas, analyzer)) = &mut state else {
                    // While macOS asks for a permission, frames pile up. The clip begins with the last
                    // of them, at the moment the recording was allowed.
                    let mut first = sample;
                    let delayed = seconds(&first) < stream.started_at - 0.5;
                    while delayed && let Ok(message) = messages.try_recv() {
                        match message {
                            Message::Frame { sample, .. } => first = sample,
                            Message::Failed(why) => bail!("{why}"),
                            Message::Stop => bail!("stopped before the first picture"),
                            _ => {}
                        }
                    }
                    start = if delayed { host_now() } else { seconds(&first) };
                    let begun = look(
                        &first,
                        |source| Canvas::start(width, height, source, |_, _| {}),
                        width,
                        height,
                    )?;
                    movie.start(first, start)?;
                    started = Instant::now()
                        .checked_sub(Duration::from_secs_f64((host_now() - start).max(0.0)))
                        .unwrap_or(started);
                    last_change = started;
                    started_at = unix_time() - (host_now() - start);
                    state = Some(begun);
                    ready()?;
                    continue;
                };
                changes.clear();
                look(
                    &sample,
                    |source| {
                        let whole = [CGRect::new(
                            Default::default(),
                            objc2_core_foundation::CGSize::new(width as f64, height as f64),
                        )];
                        let mut areas: Vec<Rect> = dirty
                            .as_deref()
                            .unwrap_or(&whole)
                            .iter()
                            .filter_map(|r| {
                                let (x, y) = (r.origin.x.floor(), r.origin.y.floor());
                                canvas.tiles(
                                    x as isize,
                                    y as isize,
                                    (r.origin.x + r.size.width - x).ceil() as isize,
                                    (r.origin.y + r.size.height - y).ceil() as isize,
                                )
                            })
                            .collect();
                        merge(&mut areas);
                        for area in areas {
                            canvas.absorb(area, source, analyzer, &mut changes, |_, _| {});
                        }
                    },
                    width,
                    height,
                )?;
                if !changes.is_empty() {
                    changed_at = seconds(&sample) - start;
                    analyzer.push(changed_at, &changes);
                    last_change = Instant::now();
                    unsettled = true;
                    movie.push(sample);
                }
            }
        }
    };
    let end = host_now();
    stream.stop();
    clicks_from.stop();
    drop(still_sender);
    let stills = still_worker
        .join()
        .map_err(|_| anyhow!("saving stills crashed"))??;
    let Some((_, analyzer)) = state else {
        bail!(
            "{}",
            failure.unwrap_or_else(|| "stopped before the first picture".into())
        );
    };
    if let Some(why) = failure {
        eprintln!("kine: the recording ended early: {why}");
    }
    let (frames, merged) = movie.finish(end)?;
    Ok(Recorded {
        analyzer,
        started_at,
        seconds: end - start,
        scale: display.scale,
        width,
        height,
        frames,
        merged,
        stills,
        clicks,
    })
}

/// Reads the pixels of a frame.
fn look<T>(
    sample: &Sample,
    read: impl FnOnce(Pixels) -> T,
    width: usize,
    height: usize,
) -> Result<T> {
    let buffer = unsafe { sample.0.image_buffer() }.context("a frame had no picture")?;
    let buffer: &CVPixelBuffer = &buffer;
    let stride = CVPixelBufferGetBytesPerRow(buffer);
    if CVPixelBufferGetWidth(buffer) != width || CVPixelBufferGetHeight(buffer) != height {
        bail!("the display changed its size");
    }
    if unsafe { CVPixelBufferLockBaseAddress(buffer, CVPixelBufferLockFlags::ReadOnly) } != 0 {
        bail!("cannot read a frame");
    }
    let data = unsafe {
        std::slice::from_raw_parts(
            CVPixelBufferGetBaseAddress(buffer).cast::<u8>(),
            stride * height,
        )
    };
    let result = read(Pixels {
        data,
        stride,
        x: 0,
        y: 0,
    });
    unsafe { CVPixelBufferUnlockBaseAddress(buffer, CVPixelBufferLockFlags::ReadOnly) };
    Ok(result)
}

fn seconds(sample: &Sample) -> f64 {
    unsafe { sample.0.presentation_time_stamp().seconds() }
}

/// The clock that frames, sound and clicks share.
fn host_now() -> f64 {
    unsafe { CMClock::host_time_clock().time().seconds() }
}
