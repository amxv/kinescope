mod analyze;
mod browser;
mod canvas;
mod clip;
mod picture;
#[cfg_attr(target_os = "macos", path = "macos/mod.rs")]
#[cfg_attr(not(target_os = "macos"), path = "linux/mod.rs")]
mod system;
mod update;

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};
use clip::{Audio, Options, Timeline, load};
use picture::Picture;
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
    /// Record a display, or a page in a browser, into a clip folder.
    Record(Record),
    /// List the displays that can be recorded.
    Displays,
    /// Print what happened in a clip.
    Show {
        clip: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Print what was on a recorded page, as text.
    Page {
        clip: PathBuf,
        /// The moment. By default the end.
        #[arg(long)]
        at: Option<f64>,
        #[arg(long)]
        json: bool,
    },
    /// Save one moment of a clip as a PNG.
    Frame {
        clip: PathBuf,
        #[arg(long)]
        at: f64,
        output: PathBuf,
    },
    /// Put the stills of a clip on one picture, at most 20, and print their times.
    Sheet { clip: PathBuf, output: PathBuf },
    /// Test a clip. Exit status 0 if true, 3 if false.
    Assert(Assert),
    /// Replace this kine with the latest release.
    Upgrade {
        /// Only say whether there is a newer one.
        #[arg(long)]
        check: bool,
    },
    /// Upgrade every day. Off unless you turn it on.
    AutoUpdate {
        #[command(subcommand)]
        action: update::AutoUpdate,
    },
}

#[derive(Args)]
struct Record {
    /// The clip folder to create. A new one in the temporary directory by default.
    output: Option<PathBuf>,
    /// Record a page instead, through the debugging address or port of a Chromium browser. It needs no window.
    #[arg(long, value_name = "ADDRESS", conflicts_with_all = ["display", "follow", "system_audio", "microphone", "exclude"])]
    browser: Option<String>,
    /// Which page, by a part of its address or title. By default the only visible one.
    #[arg(long, value_name = "TEXT", requires = "browser")]
    page: Option<String>,
    /// A display from `kine displays`. By default the one with the pointer, or $DISPLAY on Linux.
    #[arg(long)]
    display: Option<String>,
    /// Go along when the pointer moves to another display, on a Mac.
    #[arg(long)]
    follow: bool,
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
    /// Leave out the windows of this process, on a Mac.
    #[arg(long, value_name = "PID")]
    exclude: Option<i32>,
    /// Stop when the program that started kine ends.
    #[arg(long)]
    stop_with_parent: bool,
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
        Command::Displays => system::displays()?
            .iter()
            .for_each(|(id, about)| println!("{id}  {about}")),
        Command::Show { clip, json } => show(&clip, json)?,
        Command::Page { clip, at, json } => page(&clip, at, json)?,
        Command::Frame { clip, at, output } => {
            system::frame(&clip.join("video.mp4"), at)?.save(&output)?
        }
        Command::Sheet { clip, output } => sheet(&clip, &output)?,
        Command::Assert(args) => return assert(&args),
        Command::Upgrade { check } => update::upgrade(check)?,
        Command::AutoUpdate { action } => update::auto_update(&action)?,
    }
    Ok(ExitCode::SUCCESS)
}

fn event(kind: &str, folder: &Path) -> Result<()> {
    let mut out = std::io::stdout().lock();
    writeln!(
        out,
        "{}",
        serde_json::json!({ "event": kind, "clip": folder })
    )?;
    Ok(out.flush()?)
}

fn record(args: Record) -> Result<()> {
    let positive = |v: Option<f64>| v.is_none_or(|v| v.is_finite() && v > 0.0);
    if !positive(args.seconds)
        || !positive(args.until_still)
        || args.max_fps.is_some_and(|f| !(1.0..=240.0).contains(&f))
    {
        bail!("times must be above 0 and --max-fps from 1 to 240");
    }
    let name = || {
        format!(
            "kine-{}-{}",
            (clip::unix_time() * 1000.0) as u64,
            std::process::id()
        )
    };
    let folder = args
        .output
        .unwrap_or_else(|| std::env::temp_dir().join(name()));
    std::fs::create_dir(&folder).with_context(|| format!("cannot create {}", folder.display()))?;
    let folder = folder.canonicalize()?;
    std::fs::create_dir(folder.join("stills"))?;

    let (stop, trigger) = std::os::unix::net::UnixStream::pair()?;
    for signal in [libc::SIGINT, libc::SIGTERM] {
        signal_hook::low_level::pipe::register(signal, trigger.try_clone()?)?;
    }
    if args.stop_with_parent {
        system::stop_with_parent(trigger.try_clone()?);
    }
    let audio = [
        (args.system_audio, Audio::System),
        (args.microphone, Audio::Microphone),
    ];
    let options = Options {
        display: args.display,
        follow: args.follow,
        seconds: args.seconds,
        until_still: args.until_still,
        max_fps: args.max_fps,
        max_stills: 200,
        exclude: args.exclude,
        audio: audio.into_iter().filter(|a| a.0).map(|a| a.1).collect(),
    };
    let ready = || {
        if args.events {
            event("ready", &folder)
        } else {
            Ok(())
        }
    };
    let recorded = match args.browser {
        Some(browser) => {
            let target = browser::Target {
                browser,
                page: args.page,
            };
            browser::record(&target, &options, &folder, stop, ready)
                .map(|(recorded, pages)| (recorded, Some(pages)))
        }
        None => system::record(&options, &folder, stop, ready).map(|recorded| (recorded, None)),
    };
    let (recorded, pages) = match recorded {
        Ok(r) => r,
        Err(error) => {
            // Nothing in it is of use without a timeline.
            let _ = std::fs::remove_dir_all(&folder);
            return Err(error);
        }
    };
    let mut found = recorded.analyzer.finish();
    if let Some(pages) = pages {
        for a in &mut found.activities {
            a.on = pages.name(a.area, a.start, a.end);
        }
        for f in &mut found.flickers {
            f.on = pages.name_flicker(f);
        }
        std::fs::write(
            folder.join("page.json"),
            serde_json::to_vec_pretty(&pages.list())?,
        )?;
    }
    let timeline = Timeline {
        version: 1,
        started_at: recorded.started_at,
        seconds: recorded.seconds,
        width: recorded.width,
        height: recorded.height,
        scale: recorded.scale,
        displays: recorded.displays,
        frames: recorded.filmed.frames,
        merged_frames: recorded.filmed.merged,
        video_bytes: std::fs::metadata(folder.join("video.mp4"))?.len(),
        audio: options.audio,
        cpu_seconds: cpu_seconds(),
        activities: found.activities,
        flickers: found.flickers,
        animated: found.animated,
        stills: recorded.filmed.stills,
        clicks: recorded.clicks,
        visits: recorded.visits,
    };
    std::fs::write(
        folder.join("timeline.json"),
        serde_json::to_vec_pretty(&timeline)?,
    )?;
    if args.events {
        event("complete", &folder)?
    } else {
        println!("{}", folder.display())
    }
    Ok(())
}

fn cpu_seconds() -> f64 {
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) };
    [usage.ru_utime, usage.ru_stime]
        .iter()
        .map(|t| t.tv_sec as f64 + t.tv_usec as f64 / 1e6)
        .sum()
}

fn show(clip: &Path, json: bool) -> Result<()> {
    let t = load(clip)?;
    if json {
        println!("{}", serde_json::to_string(&t)?);
        return Ok(());
    }
    println!(
        "{:.1}s, {}x{}, {} frames, {} KB",
        t.seconds,
        t.width,
        t.height,
        t.frames,
        t.video_bytes / 1000
    );
    if t.animated > 0 {
        println!(
            "{} small flickers belong to an animation and are not listed",
            t.animated
        );
    }
    let mut lines: Vec<(f64, String)> = vec![];
    let place = |r: &analyze::Rect| format!("{}x{} at {},{}", r.w, r.h, r.x, r.y);
    let named = |on: &Option<String>, r: &analyze::Rect| match on {
        Some(on) => format!("{on}, {}", place(r)),
        None => place(r),
    };
    for a in &t.activities {
        lines.push((
            a.start,
            format!(
                "changed for {:.2}s, {} frames, {}",
                a.end - a.start,
                a.frames,
                named(&a.on, &a.area)
            ),
        ));
    }
    for f in &t.flickers {
        lines.push((
            f.at,
            format!(
                "FLICKER for {:.0} ms, {}",
                f.seconds * 1000.0,
                named(&f.on, &f.area)
            ),
        ));
    }
    for d in t.displays.iter().skip(1) {
        lines.push((
            d.at,
            format!("shows display {} from here on, {}", d.id, place(&d.area)),
        ));
    }
    let notes = clip::notes(clip)?;
    for p in &notes.speech {
        lines.push((p.at, format!("said: {}", p.text)));
    }
    for c in &notes.clicks {
        lines.push((
            c.at,
            format!("{}clicked {}", if c.right { "right-" } else { "" }, c.on),
        ));
    }
    // The same clicks, but known only by their place or the page.
    for c in t.clicks.iter().filter(|_| notes.clicks.is_empty()) {
        let line = match (&c.on, c.right) {
            (Some(on), false) => format!("clicked {on}"),
            (Some(on), true) => format!("right-clicked {on}"),
            (None, false) => format!("click at {:.0},{:.0}", c.x, c.y),
            (None, true) => format!("right click at {:.0},{:.0}", c.x, c.y),
        };
        lines.push((c.at, line));
    }
    for v in &t.visits {
        lines.push((v.at, format!("went to {}", v.url)));
    }
    for s in &t.stills {
        lines.push((s.at, format!("settled, {}", s.path)));
    }
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    lines
        .iter()
        .for_each(|(at, text)| println!("{at:8.3}  {text}"));
    Ok(())
}

fn page(clip: &Path, at: Option<f64>, json: bool) -> Result<()> {
    let pages = clip::pages(clip).context("this clip has no page, was a browser recorded?")?;
    let at = at.unwrap_or(f64::INFINITY);
    // The page as it was at that moment or last before it.
    let page = pages
        .iter()
        .rfind(|p| p.at <= at + 0.0005)
        .or(pages.first())
        .context("the page gave no text")?;
    if json {
        println!("{}", serde_json::to_string(page)?);
        return Ok(());
    }
    println!("{:.3}s  {}  {}", page.at, page.url, page.title);
    for e in &page.elements {
        let a = e.area;
        println!("{e}  {}x{} at {},{}", a.w, a.h, a.x, a.y);
    }
    Ok(())
}

fn sheet(clip: &Path, output: &Path) -> Result<()> {
    const MOST: usize = 20;
    let stills = load(clip)?.stills;
    if stills.is_empty() {
        bail!("the screen never settled in this clip, use `kine frame`");
    }
    let count = stills.len().min(MOST);
    let chosen: Vec<_> = (0..count)
        .map(|i| &stills[i * (stills.len() - 1) / count.saturating_sub(1).max(1)])
        .collect();
    let pictures = chosen
        .iter()
        .map(|s| Picture::open(&clip.join(&s.path)))
        .collect::<Result<Vec<_>>>()?;
    let columns = if count <= 4 { 2 } else { 4 };
    Picture::sheet(&pictures, columns, 1600 / columns).save(output)?;
    println!(
        "{columns} across, from the top left: {}",
        chosen
            .iter()
            .map(|s| format!("{:.2}s", s.at))
            .collect::<Vec<_>>()
            .join(", ")
    );
    Ok(())
}

fn assert(args: &Assert) -> Result<ExitCode> {
    if !args.no_flicker && args.settles_within.is_none() {
        bail!("choose --no-flicker or --settles-within");
    }
    let t = load(&args.clip)?;
    let mut failures = vec![];
    if args.no_flicker {
        failures.extend(
            t.flickers
                .iter()
                .map(|f| format!("flicker at {:.3}s for {:.0} ms", f.at, f.seconds * 1000.0)),
        );
    }
    if let Some(limit) = args.settles_within {
        failures.extend(
            t.activities
                .iter()
                .filter(|a| a.end - a.start > limit)
                .map(|a| format!("changes from {:.3}s took {:.2}s", a.start, a.end - a.start)),
        );
    }
    failures.iter().for_each(|f| println!("{f}"));
    Ok(ExitCode::from(if failures.is_empty() { 0 } else { 3 }))
}
