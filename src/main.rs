mod analyze;
mod browser;
mod canvas;
mod clip;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod microphone;
mod picture;
mod pointer;
mod scroll;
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
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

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
    /// Record what a command does to a page or a display, and say whether anything flickered.
    /// Exit status 0 if not, 3 if so, 4 if kine can't tell.
    Check(Check),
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
    /// Test a clip. Exit status 0 if true, 3 if false, 4 if kine can't tell.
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
    /// Read lines on stdin that switch the microphone: `microphone off SECONDS` or `microphone on SECONDS`,
    /// with the moment on the Mac's host clock. While it is off, its track is silent.
    #[arg(long)]
    control: bool,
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
struct Check {
    /// The clip folder to create, with one inside for each run if there are several. A new one in
    /// the temporary directory by default.
    output: Option<PathBuf>,
    /// Record a page instead, through the debugging address or port of a Chromium browser. It needs no window.
    #[arg(long, value_name = "ADDRESS", conflicts_with = "display")]
    browser: Option<String>,
    /// Which page, by a part of its address or title. By default the only visible one.
    #[arg(long, value_name = "TEXT", requires = "browser")]
    page: Option<String>,
    /// A display from `kine displays`. By default the one with the pointer, or $DISPLAY on Linux.
    #[arg(long)]
    display: Option<String>,
    /// Also test that every activity ended within this many seconds.
    #[arg(long)]
    settles_within: Option<f64>,
    /// Stop once the command is done and nothing has changed for this many seconds.
    #[arg(long, default_value_t = 1.0)]
    until_still: f64,
    /// Stop after this many seconds in any case.
    #[arg(long, default_value_t = 20.0)]
    seconds: f64,
    /// Do it this many times, for what happens only sometimes.
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..=100))]
    repeat: u32,
    /// What to run, after `--`. It starts once the first picture is in.
    #[arg(last = true, required = true)]
    command: Vec<String>,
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
        Command::Check(args) => return check(args),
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

fn positive(v: Option<f64>) -> bool {
    v.is_none_or(|v| v.is_finite() && v > 0.0)
}

fn record(args: Record) -> Result<()> {
    if !positive(args.seconds)
        || !positive(args.until_still)
        || args.max_fps.is_some_and(|f| !(1.0..=240.0).contains(&f))
    {
        bail!("times must be above 0 and --max-fps from 1 to 240");
    }
    let folder = create(args.output)?;
    let (stop, trigger) = std::os::unix::net::UnixStream::pair()?;
    for signal in [libc::SIGINT, libc::SIGTERM] {
        signal_hook::low_level::pipe::register(signal, trigger.try_clone()?)?;
    }
    if args.stop_with_parent {
        system::stop_with_parent(trigger.try_clone()?);
    }
    let switch = args.control.then(Arc::<microphone::Switch>::default);
    if let Some(switch) = &switch {
        switch.listen();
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
        switch,
        busy: None,
    };
    let target = args.browser.map(|browser| browser::Target {
        browser,
        page: args.page,
    });
    let ready = || {
        if args.events {
            event("ready", &folder)
        } else {
            Ok(())
        }
    };
    let timeline = film(target.as_ref(), options, &folder, stop, ready)?;
    save(&folder, &timeline)?;
    if args.events {
        event("complete", &folder)?
    } else {
        println!("{}", folder.display())
    }
    Ok(())
}

/// Makes the folder of a clip.
fn create(output: Option<PathBuf>) -> Result<PathBuf> {
    let name = || {
        format!(
            "kine-{}-{}",
            (clip::unix_time() * 1000.0) as u64,
            std::process::id()
        )
    };
    let folder = output.unwrap_or_else(|| std::env::temp_dir().join(name()));
    std::fs::create_dir(&folder).with_context(|| format!("cannot create {}", folder.display()))?;
    let folder = folder.canonicalize()?;
    std::fs::create_dir(folder.join("stills"))?;
    Ok(folder)
}

/// Written last, because a folder without it is unfinished.
fn save(folder: &Path, timeline: &Timeline) -> Result<()> {
    let data = serde_json::to_vec_pretty(timeline)?;
    Ok(std::fs::write(folder.join("timeline.json"), data)?)
}

/// Records a page or a display into a folder, and finds out what happened.
fn film(
    target: Option<&browser::Target>,
    options: Options,
    folder: &Path,
    stop: std::os::unix::net::UnixStream,
    ready: impl FnMut() -> Result<()>,
) -> Result<Timeline> {
    let recorded = match target {
        Some(target) => browser::record(target, &options, folder, stop, ready)
            .map(|(recorded, pages)| (recorded, Some(pages))),
        None => system::record(&options, folder, stop, ready).map(|recorded| (recorded, None)),
    };
    let (recorded, pages) = match recorded {
        Ok(r) => r,
        Err(error) => {
            // Nothing in it is of use without a timeline.
            let _ = std::fs::remove_dir_all(folder);
            return Err(error);
        }
    };
    let mut found = recorded.analyzer.finish();
    let mut presses = vec![];
    if let Some(pages) = pages {
        for a in &mut found.activities {
            a.on = pages.name(a.area, a.start, a.end);
        }
        for f in &mut found.flickers {
            f.on = pages.name_flicker(f);
        }
        (presses, found.flickers) = found.flickers.into_iter().partition(|f| pages.is_press(f));
        for u in &mut found.unclear {
            u.on = pages.name(u.area, u.start, u.end);
        }
        std::fs::write(
            folder.join("page.json"),
            serde_json::to_vec_pretty(&pages.list())?,
        )?;
    }
    let (hovers, flickers) = found
        .flickers
        .into_iter()
        .partition(|f| recorded.pointer.passed(f));
    Ok(Timeline {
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
        microphone_off: recorded.microphone_off,
        cpu_seconds: cpu_seconds(),
        activities: found.activities,
        flickers,
        presses,
        hovers,
        animated: found.animated,
        unclear: found.unclear,
        ended_early: recorded.ended_early,
        command: None,
        stills: recorded.filmed.stills,
        clicks: recorded.clicks,
        visits: recorded.visits,
    })
}

/// A command under way, and what is known once it is done.
struct Running {
    started_at: f64,
    process: libc::pid_t,
    waiting: std::thread::JoinHandle<std::io::Result<std::process::ExitStatus>>,
}

/// Starts a command whose output can't be mistaken for kine's own.
fn start(command: &[String], done: Arc<OnceLock<Instant>>) -> Result<Running> {
    use std::os::unix::process::CommandExt;
    let mut child = std::process::Command::new(&command[0])
        .args(&command[1..])
        .stdin(std::process::Stdio::null())
        .stdout(std::io::stderr())
        // Its own group, to stop everything that it started.
        .process_group(0)
        .spawn()
        .with_context(|| format!("cannot run {}", command[0]))?;
    Ok(Running {
        started_at: clip::unix_time(),
        process: child.id() as libc::pid_t,
        waiting: std::thread::spawn(move || {
            let status = child.wait();
            let _ = done.set(Instant::now());
            status
        }),
    })
}

fn check(args: Check) -> Result<ExitCode> {
    if !positive(Some(args.seconds))
        || !positive(Some(args.until_still))
        || !positive(args.settles_within)
    {
        bail!("times must be above 0");
    }
    let stopped = Arc::new(AtomicBool::new(false));
    for signal in [libc::SIGINT, libc::SIGTERM] {
        signal_hook::flag::register(signal, stopped.clone())?;
    }
    if args.repeat > 1
        && let Some(all) = &args.output
    {
        std::fs::create_dir(all).with_context(|| format!("cannot create {}", all.display()))?;
    }
    let mut verdicts = vec![];
    for run in 1..=args.repeat {
        let output = match &args.output {
            Some(all) if args.repeat > 1 => Some(all.join(run.to_string())),
            output => output.clone(),
        };
        let (folder, timeline) = try_once(&args, output, &stopped)?;
        let verdict = Verdict::new(&timeline, true, args.settles_within);
        if args.repeat == 1 {
            print(&folder, &timeline)?;
        } else {
            println!("run {run} of {}: {}", args.repeat, verdict.word());
        }
        verdict.print();
        println!("{}", folder.display());
        verdicts.push(verdict);
    }
    if args.repeat > 1 {
        let count = |code| verdicts.iter().filter(|v| v.code() == code).count();
        println!(
            "{} passed, {} failed, {} unclear",
            count(PASSED),
            count(FAILED),
            count(UNCLEAR)
        );
    }
    let codes: Vec<u8> = verdicts.iter().map(Verdict::code).collect();
    // One flicker is a fact, however many runs were unclear.
    let worst = [FAILED, UNCLEAR].into_iter().find(|c| codes.contains(c));
    Ok(ExitCode::from(worst.unwrap_or(PASSED)))
}

/// Records one run of the command until the screen is quiet after it.
fn try_once(
    args: &Check,
    output: Option<PathBuf>,
    stopped: &AtomicBool,
) -> Result<(PathBuf, Timeline)> {
    let folder = create(output)?;
    let (stop, trigger) = std::os::unix::net::UnixStream::pair()?;
    let signals = [libc::SIGINT, libc::SIGTERM]
        .into_iter()
        .map(|s| {
            Ok(signal_hook::low_level::pipe::register(
                s,
                trigger.try_clone()?,
            )?)
        })
        .collect::<Result<Vec<_>>>()?;
    let done = Arc::new(OnceLock::new());
    let options = Options {
        display: args.display.clone(),
        follow: false,
        seconds: Some(args.seconds),
        until_still: Some(args.until_still),
        max_fps: None,
        max_stills: 200,
        exclude: None,
        audio: vec![],
        switch: None,
        busy: Some(done.clone()),
    };
    let target = args.browser.clone().map(|browser| browser::Target {
        browser,
        page: args.page.clone(),
    });
    let mut running = None;
    let filmed = film(target.as_ref(), options, &folder, stop, || {
        running = Some(start(&args.command, done.clone())?);
        Ok(())
    });
    signals.into_iter().for_each(|s| {
        signal_hook::low_level::unregister(s);
    });
    let finished = done.get().is_some();
    let ran = match running {
        Some(running) => {
            if !finished {
                unsafe { libc::kill(-running.process, libc::SIGTERM) };
            }
            let status = running.waiting.join();
            let status =
                status.map_err(|_| anyhow::anyhow!("waiting for the command crashed"))??;
            Some((running.started_at, status))
        }
        None => None,
    };
    let mut timeline = filmed?;
    let (started_at, status) = ran.context("the command never started")?;
    let since = |at: f64| (at - timeline.started_at).max(0.0);
    let ago = done.get().map_or(0.0, |at| at.elapsed().as_secs_f64());
    timeline.command = Some(clip::Ran {
        start: since(started_at),
        end: since(clip::unix_time() - ago),
    });
    save(&folder, &timeline)?;
    let clip = folder.display();
    if stopped.load(Ordering::Relaxed) {
        bail!("stopped, {clip} has what was recorded until then");
    }
    if !finished && timeline.ended_early.is_none() {
        bail!(
            "the command was not done after {} seconds and was stopped. Allow more with --seconds. See {clip}",
            args.seconds
        );
    }
    if finished && !status.success() {
        bail!("the command failed with {status}, so nothing was checked. See {clip}");
    }
    Ok((folder, timeline))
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
    print(clip, &t)
}

fn print(clip: &Path, t: &Timeline) -> Result<()> {
    println!(
        "{:.1}s, {}x{}, {} frames, {} KB",
        t.seconds,
        t.width,
        t.height,
        t.frames,
        t.video_bytes / 1000
    );
    if let Some(why) = &t.ended_early {
        println!("ended early: {why}");
    }
    if t.animated > 0 {
        println!(
            "{} small flickers belong to an animation or to something that slid, and are not listed",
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
    for p in &t.presses {
        lines.push((
            p.at,
            format!(
                "looked pressed for {:.0} ms, {}",
                p.seconds * 1000.0,
                named(&p.on, &p.area)
            ),
        ));
    }
    for h in &t.hovers {
        lines.push((
            h.at,
            format!(
                "showed for {:.0} ms while the pointer moved, {}",
                h.seconds * 1000.0,
                named(&h.on, &h.area)
            ),
        ));
    }
    for u in &t.unclear {
        lines.push((
            u.start,
            format!(
                "moved for {:.2}s, which can hide a flicker, {}",
                u.end - u.start,
                named(&u.on, &u.area)
            ),
        ));
    }
    if let Some(ran) = &t.command {
        lines.push((ran.start, "the command started".into()));
        if ran.end <= t.seconds {
            lines.push((ran.end, "the command was done".into()));
        }
    }
    for o in &t.microphone_off {
        lines.push((
            o.start,
            format!("the microphone was off for {:.2}s", o.end - o.start),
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
    let verdict = Verdict::new(&load(&args.clip)?, args.no_flicker, args.settles_within);
    verdict.print();
    Ok(ExitCode::from(verdict.code()))
}

const PASSED: u8 = 0;
const FAILED: u8 = 3;
const UNCLEAR: u8 = 4;

/// What a clip says about the tests, and what it can't say.
struct Verdict {
    failures: Vec<String>,
    unclear: Vec<String>,
}

impl Verdict {
    fn new(t: &Timeline, no_flicker: bool, settles_within: Option<f64>) -> Self {
        let (mut failures, mut unclear) = (vec![], vec![]);
        let on = |on: &Option<String>| on.as_ref().map_or(String::new(), |on| format!(", {on}"));
        if no_flicker {
            failures.extend(t.flickers.iter().map(|f| {
                let ms = f.seconds * 1000.0;
                format!("flicker at {:.3}s for {ms:.0} ms{}", f.at, on(&f.on))
            }));
            unclear.extend(t.unclear.iter().map(|u| {
                format!(
                    "can't tell from {:.3}s to {:.3}s: movement can hide a flicker{}",
                    u.start,
                    u.end,
                    on(&u.on)
                )
            }));
            unclear.extend(t.hovers.iter().map(|h| {
                let ms = h.seconds * 1000.0;
                format!(
                    "can't tell at {:.3}s: something showed for {ms:.0} ms while the pointer moved{}",
                    h.at,
                    on(&h.on)
                )
            }));
        }
        if let Some(limit) = settles_within {
            failures.extend(
                t.activities
                    .iter()
                    .filter(|a| a.end - a.start > limit)
                    .map(|a| format!("changes from {:.3}s took {:.2}s", a.start, a.end - a.start)),
            );
        }
        if let Some(why) = &t.ended_early {
            unclear.push(format!("can't tell from {:.3}s: {why}", t.seconds));
        } else if let Some(ran) = &t.command
            && t.activities.iter().all(|a| a.end < ran.start)
        {
            unclear.push("can't tell: the command changed nothing that can be seen".into());
        }
        Self { failures, unclear }
    }

    fn code(&self) -> u8 {
        match (self.failures.is_empty(), self.unclear.is_empty()) {
            (false, _) => FAILED,
            (true, false) => UNCLEAR,
            (true, true) => PASSED,
        }
    }

    fn word(&self) -> &'static str {
        match self.code() {
            FAILED => "failed",
            UNCLEAR => "unclear",
            _ => "passed",
        }
    }

    fn print(&self) {
        let lines = self.failures.iter().chain(&self.unclear);
        lines.for_each(|line| println!("{line}"));
    }
}
