//! Records Mac displays with ScreenCaptureKit. The system tells which parts of a frame
//! are new and the video encoder is hardware, so the processor only compares tiles.
mod clicks;
mod film;
mod guard;
mod mouse;
mod movie;
mod stream;
mod voice;

use crate::analyze::{Rect, SETTLE_SECONDS};
use crate::canvas::{Canvas, Pixels, merge};
use crate::clip::{Audio, Click, Filmed, Options, Recorded, Shown, unix_time};
use crate::pointer::Pointer;
use anyhow::{Context, Result, anyhow, bail};
use objc2_core_foundation::{CGPoint, CGRect};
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

pub use film::Film;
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
    let mut list = stream::displays()?;
    // An app that starts kine and then opens its first window is not listed at once.
    for _ in 0..10 {
        if options
            .exclude
            .is_none_or(|pid| list.iter().any(|d| d.knows(pid)))
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
        list = stream::displays()?;
    }
    let first = match &options.display {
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
    let (width, height) = (first.width, first.height);
    let (sender, messages) = channel();
    std::thread::spawn({
        let sender = sender.clone();
        move || {
            let _ = stop.read(&mut [0]);
            let _ = sender.send(Message::Stop);
        }
    });
    // Beside the start of the capture, because both take their time.
    let mut making = Some(std::thread::spawn({
        let (path, audio) = (folder.join("video.mp4"), options.audio.clone());
        move || movie::Movie::create(&path, width, height, &audio)
    }));
    let mut movie: Option<movie::Movie> = None;
    let clicks_from = clicks::watch(sender.clone());
    let pointer_from = mouse::follow(sender.clone());
    let stream = Stream::start(first, options, sender)?;

    // Stills are compressed beside the recording, which must keep up with the screen.
    let saving = film::Stills::start(folder, width, height);

    let recorded_voice = options.audio.contains(&Audio::Microphone);
    let switch = options.switch.as_ref().filter(|_| recorded_voice);
    let mut voice = switch.map(|s| voice::Voice::new(s.clone()));
    let mut state = None;
    let mut started = Instant::now();
    let mut start = 0.0;
    let mut started_at = 0.0;
    let mut last_change = started;
    // When it last showed something new, which a blinking caret doesn't.
    let mut last_new = started;
    let mut changed_at = 0.0;
    let mut unsettled = false;
    let mut stills = 0;
    let mut clicks = vec![];
    let mut pointer = Pointer::default();
    let mut display = first;
    let mut shown = vec![fit(first, 0.0, width, height)];
    // Since when the pointer has been on another display.
    let mut away: Option<Instant> = None;
    let mut looked = started;
    let mut follow = options.follow;
    let mut changes = vec![];
    let settle = Duration::from_secs_f64(SETTLE_SECONDS);
    let mut failure = loop {
        let now = Instant::now();
        if state.is_none() && now >= started + Duration::from_secs(10) {
            break Some("the screen sent no picture for 10 seconds".into());
        }
        let end = options
            .seconds
            .map(|s| started + Duration::from_secs_f64(s));
        if state.is_some()
            && (end.is_some_and(|e| now >= e)
                || options.quiet_by(last_new).is_some_and(|q| now >= q))
        {
            break None;
        }
        if unsettled && now >= last_change + settle {
            unsettled = false;
            if let Some((canvas, _)) = &state
                && stills < options.max_stills
            {
                stills += 1;
                saving.save(changed_at, canvas);
            }
        }
        if follow && state.is_some() && now >= looked + LOOK {
            looked = now;
            let there = stream::pointer()
                .and_then(|p| list.iter().find(|d| d.contains(p)))
                .filter(|d| d.id != display.id);
            let since = there.map(|_| away.unwrap_or(now));
            away = since;
            if let (Some(there), Some(since)) = (there, since)
                && now >= since + STAY
            {
                away = None;
                match stream.show(there, options.exclude) {
                    Ok(()) => {
                        display = there;
                        shown.push(fit(there, host_now() - start, width, height));
                    }
                    Err(why) => {
                        eprintln!("kine: stays on display {}: {why:#}", display.id);
                        follow = false;
                    }
                }
            }
        }
        if let Some(movie) = &mut movie {
            movie.retry();
        }
        let wake = [
            end,
            options.quiet_by(last_new),
            unsettled.then_some(last_change + settle),
            (follow && state.is_some()).then_some(looked + LOOK),
            movie
                .as_ref()
                .is_some_and(movie::Movie::behind)
                .then_some(now + Duration::from_millis(5)),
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
                if state.is_some() && host >= start && display.contains(CGPoint::new(x, y)) {
                    // A press by a program can be too short to be seen otherwise.
                    pointer.pressed(host - start);
                    let now = shown[shown.len() - 1];
                    clicks.push(Click {
                        at: host - start,
                        x: now.area.x as f64 + (x - display.frame.origin.x) * now.scale,
                        y: now.area.y as f64 + (y - display.frame.origin.y) * now.scale,
                        right,
                        on: None,
                    });
                }
            }
            Message::Pointer { host, at, pressed } => {
                if state.is_some() && host >= start && display.contains(at) {
                    if pressed {
                        pointer.pressed(host - start);
                    } else {
                        pointer.moved(host - start);
                    }
                }
            }
            Message::Audio(kind, sample) => {
                let Some(movie) = movie.as_ref().filter(|_| seconds(&sample) >= start) else {
                    continue;
                };
                if let Some(voice) = &mut voice
                    && kind == Audio::Microphone
                {
                    let passed = voice
                        .push(sample)
                        .and_then(|()| voice.pass(host_now(), movie));
                    if let Err(why) = passed {
                        break Some(why.to_string());
                    }
                } else {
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
                    started = Instant::now()
                        .checked_sub(Duration::from_secs_f64((host_now() - start).max(0.0)))
                        .unwrap_or(started);
                    last_change = started;
                    last_new = started;
                    started_at = unix_time() - (host_now() - start);
                    state = Some(begun);
                    ready()?;
                    if let Some(making) = making.take() {
                        let mut made = making
                            .join()
                            .map_err(|_| anyhow!("creating the video crashed"))??;
                        made.start(first, start);
                        movie = Some(made);
                    }
                    continue;
                };
                changes.clear();
                // What is said to have changed is right only for a display in its own size. Right
                // after the beginning and after a change of display, frames may have been skipped.
                let known = display.id == first.id
                    && seconds(&sample) - start > shown[shown.len() - 1].at + 1.0;
                let dirty = dirty.filter(|_| known);
                let seen = look(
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
                );
                if let Err(why) = seen {
                    break Some(why.to_string());
                }
                if !changes.is_empty() {
                    changed_at = seconds(&sample) - start;
                    let new = analyzer.push(changed_at, &changes);
                    last_change = Instant::now();
                    if new {
                        last_new = last_change;
                    }
                    unsettled = true;
                    if let Some(movie) = &mut movie {
                        movie.push(sample);
                    }
                }
            }
        }
    };
    let end = host_now();
    stream.stop();
    clicks_from.stop();
    pointer_from.stop();
    if let (Some(voice), Some(movie)) = (voice, &movie)
        && let Err(why) = voice.finish(end, movie)
    {
        failure.get_or_insert(why.to_string());
    }
    let stills = saving.finish()?;
    let Some((_, analyzer)) = state else {
        bail!(
            "{}",
            failure.unwrap_or_else(|| "stopped before the first picture".into())
        );
    };
    if let Some(why) = &failure {
        eprintln!("kine: the recording ended early: {why}");
    }
    let (frames, merged) = movie.context("the video was not started")?.finish(end)?;
    Ok(Recorded {
        analyzer,
        pointer,
        started_at,
        seconds: end - start,
        scale: first.scale,
        displays: shown,
        width,
        height,
        filmed: Filmed {
            frames,
            merged,
            stills,
        },
        clicks,
        visits: vec![],
        microphone_off: switch.map_or(vec![], |s| s.spans(start, end)),
        ended_early: failure,
    })
}

/// How often to look where the pointer is, and how long it must stay on another display.
const LOOK: Duration = Duration::from_millis(100);
const STAY: Duration = Duration::from_millis(250);

/// The place of a display in the video, in the middle and as large as it fits.
fn fit(display: &stream::Display, at: f64, width: usize, height: usize) -> Shown {
    let points = display.frame.size;
    let scale = (width as f64 / points.width).min(height as f64 / points.height);
    let (w, h) = (
        (points.width * scale).round() as usize,
        (points.height * scale).round() as usize,
    );
    Shown {
        at,
        id: display.id,
        scale,
        area: Rect {
            x: (width.saturating_sub(w)) / 2,
            y: (height.saturating_sub(h)) / 2,
            w: w.min(width),
            h: h.min(height),
        },
    }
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
