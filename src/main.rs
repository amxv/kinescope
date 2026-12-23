mod analyze;
mod capture;
mod encode;
mod mp4;

use analyze::{Activity, Flicker};
use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};
use openh264::formats::YUVSource;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Record a screen so an agent can check what changed, when and where.
#[derive(Parser)]
#[command(name = "kine", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Record a display into a clip folder.
    Record(Record),
    /// Print what happened in a clip.
    Show { clip: PathBuf, #[arg(long)] json: bool },
    /// Save one moment of a clip as a PNG.
    Frame { clip: PathBuf, #[arg(long)] at: f64, output: PathBuf },
    /// Test a clip. Exit status 0 if true, 3 if false.
    Assert(Assert),
}

#[derive(Args)]
struct Record {
    /// The clip folder to create. A new one in the temporary directory by default.
    output: Option<PathBuf>,
    /// The X display, $DISPLAY by default.
    #[arg(long)]
    display: Option<String>,
    /// Stop after this many seconds. Without it, stop with Ctrl-C.
    #[arg(long)]
    seconds: Option<f64>,
    /// Stop once nothing has changed for this many seconds.
    #[arg(long)]
    until_still: Option<f64>,
    /// The most frames to capture in one second.
    #[arg(long, default_value_t = 60.0)]
    max_fps: f64,
    /// Print a `ready` line before and a `complete` line after recording.
    #[arg(long)]
    events: bool,
}

#[derive(Args)]
struct Assert {
    clip: PathBuf,
    /// Nothing flashed.
    #[arg(long)]
    no_flicker: bool,
    /// Every activity ended within this many seconds.
    #[arg(long)]
    settles_within: Option<f64>,
}

#[derive(Serialize, Deserialize)]
struct Still {
    at: f64,
    path: String,
}

/// The contents of timeline.json. Times are seconds from the start of the video.
#[derive(Serialize, Deserialize)]
struct Timeline {
    version: u32,
    /// Unix time of second 0, to line the clip up with logs.
    started_at: f64,
    seconds: f64,
    width: usize,
    height: usize,
    frames: usize,
    merged_frames: usize,
    video_bytes: u64,
    /// Processor time kine used.
    cpu_seconds: f64,
    activities: Vec<Activity>,
    flickers: Vec<Flicker>,
    stills: Vec<Still>,
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("kine: {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<ExitCode> {
    match cli.command {
        Command::Record(args) => record(args)?,
        Command::Show { clip, json } => show(&clip, json)?,
        Command::Frame { clip, at, output } => frame(&clip, at, &output)?,
        Command::Assert(args) => return assert(&args),
    }
    Ok(ExitCode::SUCCESS)
}

fn event(kind: &str, folder: &Path) -> Result<()> {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{}", serde_json::json!({ "event": kind, "clip": folder }))?;
    Ok(out.flush()?)
}

fn record(args: Record) -> Result<()> {
    let positive = |v: Option<f64>| v.is_none_or(|v| v.is_finite() && v > 0.0);
    if !positive(args.seconds) || !positive(args.until_still) || !(1.0..=240.0).contains(&args.max_fps) {
        bail!("times must be above 0 and --max-fps from 1 to 240");
    }
    let screen = capture::Screen::open(args.display.as_deref())?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?;
    let folder = args.output.unwrap_or_else(|| std::env::temp_dir().join(format!("kine-{}-{}", now.as_millis(), std::process::id())));
    std::fs::create_dir(&folder).with_context(|| format!("cannot create {}", folder.display()))?;
    let folder = folder.canonicalize()?;
    std::fs::create_dir(folder.join("stills"))?;

    let (stop, trigger) = std::os::unix::net::UnixStream::pair()?;
    for signal in [libc::SIGINT, libc::SIGTERM] {
        signal_hook::low_level::pipe::register(signal, trigger.try_clone()?)?;
    }
    let (width, height) = (screen.width, screen.height);
    let video = encode::Video::create(&folder, width, height, args.max_fps)?;
    let waiting = Arc::new(AtomicUsize::new(0));
    let (sender, receiver) = std::sync::mpsc::sync_channel(64);
    let worker = std::thread::Builder::new().name("encode".into()).spawn({
        let (folder, waiting) = (folder.clone(), waiting.clone());
        move || video.run(&folder, receiver, || waiting.fetch_sub(1, Ordering::Relaxed) > 5)
    })?;

    let limits = capture::Limits { seconds: args.seconds, until_still: args.until_still, max_fps: args.max_fps, max_stills: 200 };
    let mut started_at = 0.0;
    let captured = screen.run(&limits, stop.as_raw_fd(), || {
        started_at = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs_f64();
        if args.events { event("ready", &folder)? }
        Ok(())
    }, |message| {
        if matches!(message, capture::Message::Update(_)) {
            waiting.fetch_add(1, Ordering::Relaxed);
        }
        sender.send(message).is_ok()
    });
    drop(sender);
    let encoded = worker.join().map_err(|_| anyhow::anyhow!("the encoder crashed"))?;
    let ((analyzer, seconds), (encoded, writer)) = (captured?, encoded?);
    let video_bytes = writer.finish(seconds)?;
    let timeline = Timeline {
        version: 1, started_at, seconds, width, height, frames: encoded.frames, merged_frames: encoded.merged,
        video_bytes, cpu_seconds: cpu_seconds(), activities: analyzer.activities, flickers: analyzer.flickers,
        stills: encoded.stills.into_iter().map(|(at, path)| Still { at, path }).collect(),
    };
    std::fs::write(folder.join("timeline.json"), serde_json::to_vec_pretty(&timeline)?)?;
    if args.events { event("complete", &folder)? } else { println!("{}", folder.display()) }
    Ok(())
}

fn cpu_seconds() -> f64 {
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) };
    [usage.ru_utime, usage.ru_stime].iter().map(|t| t.tv_sec as f64 + t.tv_usec as f64 / 1e6).sum()
}

fn load(clip: &Path) -> Result<Timeline> {
    let path = clip.join("timeline.json");
    let data = std::fs::read(&path).with_context(|| format!("cannot read {}", path.display()))?;
    Ok(serde_json::from_slice(&data)?)
}

fn show(clip: &Path, json: bool) -> Result<()> {
    let t = load(clip)?;
    if json {
        println!("{}", serde_json::to_string(&t)?);
        return Ok(());
    }
    println!("{:.1}s, {}x{}, {} frames, {} KB", t.seconds, t.width, t.height, t.frames, t.video_bytes / 1000);
    let mut lines: Vec<(f64, String)> = vec![];
    let place = |r: &analyze::Rect| format!("{}x{} at {},{}", r.w, r.h, r.x, r.y);
    for a in &t.activities {
        lines.push((a.start, format!("changed for {:.2}s, {} frames, {}", a.end - a.start, a.frames, place(&a.area))));
    }
    for f in &t.flickers {
        lines.push((f.at, format!("FLICKER for {:.0} ms, {}", f.seconds * 1000.0, place(&f.area))));
    }
    for s in &t.stills {
        lines.push((s.at, format!("settled, {}", s.path)));
    }
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    lines.iter().for_each(|(at, text)| println!("{at:8.3}  {text}"));
    Ok(())
}

fn frame(clip: &Path, at: f64, output: &Path) -> Result<()> {
    let units = mp4::read(&clip.join("video.mp4"))?;
    let mut decoder = openh264::decoder::Decoder::new()?;
    let mut found = None;
    for unit in units.iter().take_while(|u| u.seconds <= at + 0.0005) {
        if let Some(picture) = decoder.decode(&unit.annex_b)? {
            let (w, h) = picture.dimensions();
            let mut rgb = vec![0; w * h * 3];
            picture.write_rgb8(&mut rgb);
            found = Some((w, h, rgb));
        }
    }
    let (w, h, rgb) = found.context("the clip has no frame at that time")?;
    encode::png(output, w, h, &rgb)
}

fn assert(args: &Assert) -> Result<ExitCode> {
    if !args.no_flicker && args.settles_within.is_none() {
        bail!("choose --no-flicker or --settles-within");
    }
    let t = load(&args.clip)?;
    let mut failures = vec![];
    if args.no_flicker {
        failures.extend(t.flickers.iter().map(|f| format!("flicker at {:.3}s for {:.0} ms", f.at, f.seconds * 1000.0)));
    }
    if let Some(limit) = args.settles_within {
        failures.extend(t.activities.iter().filter(|a| a.end - a.start > limit)
            .map(|a| format!("changes from {:.3}s took {:.2}s", a.start, a.end - a.start)));
    }
    failures.iter().for_each(|f| println!("{f}"));
    Ok(ExitCode::from(if failures.is_empty() { 0 } else { 3 }))
}
