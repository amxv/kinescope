mod analyze;
mod canvas;
mod clip;
mod picture;
#[cfg_attr(target_os = "macos", path = "macos/mod.rs")]
#[cfg_attr(not(target_os = "macos"), path = "linux/mod.rs")]
mod system;

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};
use clip::{Audio, Options, Timeline, load};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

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
    /// List the displays that can be recorded.
    Displays,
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
    /// A display from `kine displays`. By default the one with the pointer, or $DISPLAY on Linux.
    #[arg(long)]
    display: Option<String>,
    /// Also record what the computer plays.
    #[arg(long)]
    system_audio: bool,
    /// Also record the microphone.
    #[arg(long)]
    microphone: bool,
    /// Stop after this many seconds. Without it, stop with Ctrl-C.
    #[arg(long)]
    seconds: Option<f64>,
    /// Stop once nothing has changed for this many seconds.
    #[arg(long)]
    until_still: Option<f64>,
    /// The most frames to capture in one second. By default all that a Mac's display shows, or 60 on Linux.
    #[arg(long)]
    max_fps: Option<f64>,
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
        Command::Displays => system::displays()?.iter().for_each(|(id, about)| println!("{id}  {about}")),
        Command::Show { clip, json } => show(&clip, json)?,
        Command::Frame { clip, at, output } => system::frame(&clip.join("video.mp4"), at)?.save(&output)?,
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
    if !positive(args.seconds) || !positive(args.until_still) || args.max_fps.is_some_and(|f| !(1.0..=240.0).contains(&f)) {
        bail!("times must be above 0 and --max-fps from 1 to 240");
    }
    let name = || format!("kine-{}-{}", (clip::unix_time() * 1000.0) as u64, std::process::id());
    let folder = args.output.unwrap_or_else(|| std::env::temp_dir().join(name()));
    std::fs::create_dir(&folder).with_context(|| format!("cannot create {}", folder.display()))?;
    let folder = folder.canonicalize()?;
    std::fs::create_dir(folder.join("stills"))?;

    let (stop, trigger) = std::os::unix::net::UnixStream::pair()?;
    for signal in [libc::SIGINT, libc::SIGTERM] {
        signal_hook::low_level::pipe::register(signal, trigger.try_clone()?)?;
    }
    let audio = [(args.system_audio, Audio::System), (args.microphone, Audio::Microphone)];
    let options = Options {
        display: args.display,
        seconds: args.seconds,
        until_still: args.until_still,
        max_fps: args.max_fps,
        max_stills: 200,
        audio: audio.into_iter().filter(|a| a.0).map(|a| a.1).collect(),
    };
    let recorded = system::record(&options, &folder, stop, || if args.events { event("ready", &folder) } else { Ok(()) });
    let recorded = match recorded {
        Ok(r) => r,
        Err(error) => {
            // Nothing in it is of use without a timeline.
            let _ = std::fs::remove_dir_all(&folder);
            return Err(error);
        }
    };
    let found = recorded.analyzer.finish();
    let timeline = Timeline {
        version: 1,
        started_at: recorded.started_at,
        seconds: recorded.seconds,
        width: recorded.width,
        height: recorded.height,
        scale: recorded.scale,
        frames: recorded.frames,
        merged_frames: recorded.merged,
        video_bytes: std::fs::metadata(folder.join("video.mp4"))?.len(),
        audio: options.audio,
        cpu_seconds: cpu_seconds(),
        activities: found.activities,
        flickers: found.flickers,
        animated: found.animated,
        stills: recorded.stills,
        clicks: recorded.clicks,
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

fn show(clip: &Path, json: bool) -> Result<()> {
    let t = load(clip)?;
    if json {
        println!("{}", serde_json::to_string(&t)?);
        return Ok(());
    }
    println!("{:.1}s, {}x{}, {} frames, {} KB", t.seconds, t.width, t.height, t.frames, t.video_bytes / 1000);
    if t.animated > 0 {
        println!("{} small flickers belong to an animation and are not listed", t.animated);
    }
    let mut lines: Vec<(f64, String)> = vec![];
    let place = |r: &analyze::Rect| format!("{}x{} at {},{}", r.w, r.h, r.x, r.y);
    for a in &t.activities {
        lines.push((a.start, format!("changed for {:.2}s, {} frames, {}", a.end - a.start, a.frames, place(&a.area))));
    }
    for f in &t.flickers {
        lines.push((f.at, format!("FLICKER for {:.0} ms, {}", f.seconds * 1000.0, place(&f.area))));
    }
    for c in &t.clicks {
        lines.push((c.at, format!("{}click at {:.0},{:.0}", if c.right { "right " } else { "" }, c.x, c.y)));
    }
    for s in &t.stills {
        lines.push((s.at, format!("settled, {}", s.path)));
    }
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    lines.iter().for_each(|(at, text)| println!("{at:8.3}  {text}"));
    Ok(())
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
