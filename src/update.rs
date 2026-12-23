//! `kine upgrade` and `kine auto-update`. The system keeps the schedule, so kine never runs in
//! the background itself. Nothing else in kine uses the network.
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;

const RELEASES: &str = "https://github.com/amxv/kinescope/releases";
const SERVICE: &str = "com.amxv.kine.auto-update";

pub fn upgrade(check: bool) -> Result<()> {
    let own = installed()?;
    let current = env!("CARGO_PKG_VERSION");
    let latest = latest()?;
    if parse(&latest) <= parse(current) {
        println!("kine {current} is the latest version");
        return Ok(());
    }
    if check {
        println!("kine {latest} is available, this is {current}. Install it with `kine upgrade`");
        return Ok(());
    }
    // Each release brings the installer that knows its archives.
    let script = curl(&[&format!("{RELEASES}/download/v{latest}/install.sh")])?;
    let done = Command::new("sh")
        .args(["-c", &script, "install.sh", "--version", &latest, "--dir"])
        .arg(own.parent().context("kine has no folder")?)
        .status()?;
    if !done.success() {
        bail!("the upgrade failed, this is still {current}");
    }
    Ok(())
}

/// The kine that an upgrade may replace.
fn installed() -> Result<PathBuf> {
    let own = std::env::current_exe()?.canonicalize()?;
    let app = own
        .ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "app"));
    if let Some(app) = app {
        bail!(
            "this kine belongs to {} and is updated with it",
            app.file_stem().unwrap_or_default().to_string_lossy()
        );
    }
    if own.file_name().is_none_or(|name| name != "kine") {
        bail!("{} was renamed, so it can't be replaced", own.display());
    }
    Ok(own)
}

/// Asks where the page of the latest release leads, which needs no account and has no quota.
fn latest() -> Result<String> {
    let url = curl(&[
        "-I",
        "-o",
        "/dev/null",
        "-w",
        "%{url_effective}",
        &format!("{RELEASES}/latest"),
    ])?;
    version_in(&url).with_context(|| format!("found no release at {RELEASES}"))
}

fn version_in(url: &str) -> Option<String> {
    let version = url
        .trim()
        .strip_prefix(RELEASES)?
        .strip_prefix("/tag/v")?
        .to_string();
    parse(&version).map(|_| version)
}

fn parse(version: &str) -> Option<[u32; 3]> {
    let parts: Vec<u32> = version
        .split('.')
        .map(|p| p.parse().ok())
        .collect::<Option<_>>()?;
    parts.try_into().ok()
}

fn curl(args: &[&str]) -> Result<String> {
    run(
        "curl",
        &[
            &["--proto", "=https", "--tlsv1.2", "-fsSL", "--retry", "3"][..],
            args,
        ]
        .concat(),
    )
}

fn run(program: &str, args: &[&str]) -> Result<String> {
    let out = Command::new(program)
        .args(args)
        .output()
        .with_context(|| format!("cannot run {program}"))?;
    if !out.status.success() {
        bail!(
            "{program} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8(out.stdout)?)
}

#[derive(clap::Subcommand)]
pub enum AutoUpdate {
    /// Look for a new version every day and install it.
    On,
    /// Stop doing that.
    Off,
    /// Say whether it is on.
    Status,
}

/// The schedule is the only record of the choice, so the two can't disagree.
pub fn auto_update(action: &AutoUpdate) -> Result<()> {
    let own = installed()?;
    let home = PathBuf::from(std::env::var_os("HOME").context("HOME is not set")?);
    let files = schedule(&own, &home)?;
    match action {
        AutoUpdate::Status => {
            let on = files.iter().all(|(path, _)| path.exists());
            println!("automatic updates are {}", if on { "on" } else { "off" });
        }
        AutoUpdate::On => {
            stop(&files);
            for (path, text) in &files {
                std::fs::create_dir_all(path.parent().context("no folder")?)?;
                std::fs::write(path, text)?;
            }
            if let Err(error) = start(&files) {
                remove(&files)?;
                return Err(error.context("cannot schedule automatic updates"));
            }
            println!("automatic updates are on, once a day. Stop them with `kine auto-update off`");
        }
        AutoUpdate::Off => {
            stop(&files);
            remove(&files)?;
            println!("automatic updates are off");
        }
    }
    Ok(())
}

type Files = Vec<(PathBuf, String)>;

fn remove(files: &Files) -> Result<()> {
    for (path, _) in files.iter().filter(|(path, _)| path.exists()) {
        std::fs::remove_file(path).with_context(|| format!("cannot remove {}", path.display()))?;
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn schedule(own: &Path, home: &Path) -> Result<Files> {
    let escape = |path: &Path| {
        path.to_string_lossy()
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let text = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>{SERVICE}</string>
<key>ProgramArguments</key><array><string>{}</string><string>upgrade</string></array>
<key>RunAtLoad</key><true/>
<key>StartInterval</key><integer>86400</integer>
<key>ProcessType</key><string>Background</string>
<key>StandardErrorPath</key><string>{}</string>
</dict></plist>
"#,
        escape(own),
        escape(&home.join("Library/Logs/kine-auto-update.log"))
    );
    let agents = home.join("Library/LaunchAgents");
    Ok(vec![(agents.join(format!("{SERVICE}.plist")), text)])
}

#[cfg(target_os = "macos")]
fn domain() -> String {
    format!("gui/{}", unsafe { libc::getuid() })
}

#[cfg(target_os = "macos")]
fn start(files: &Files) -> Result<()> {
    // Without a desktop session, as over SSH, launchd reads the file at the next login.
    if run("launchctl", &["print", &domain()]).is_ok() {
        run(
            "launchctl",
            &["bootstrap", &domain(), &files[0].0.to_string_lossy()],
        )?;
    }
    Ok(())
}

/// Fails if there is nothing to stop.
#[cfg(target_os = "macos")]
fn stop(_: &Files) {
    let _ = run(
        "launchctl",
        &["bootout", &format!("{}/{SERVICE}", domain())],
    );
}

#[cfg(not(target_os = "macos"))]
fn schedule(own: &Path, home: &Path) -> Result<Files> {
    let path = own
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('%', "%%")
        .replace('$', "$$");
    let units = std::env::var_os("XDG_CONFIG_HOME")
        .map_or_else(|| home.join(".config"), PathBuf::from)
        .join("systemd/user");
    Ok(vec![
        (
            units.join(format!("{SERVICE}.service")),
            format!(
                "[Unit]\nDescription=Update kine\n\n[Service]\nType=oneshot\nExecStart=\"{path}\" upgrade\n"
            ),
        ),
        (
            units.join(format!("{SERVICE}.timer")),
            "[Unit]\nDescription=Update kine every day\n\n[Timer]\nOnCalendar=daily\nPersistent=true\n\
             RandomizedDelaySec=1h\n\n[Install]\nWantedBy=timers.target\n"
                .to_string(),
        ),
    ])
}

#[cfg(not(target_os = "macos"))]
fn start(_: &Files) -> Result<()> {
    run("systemctl", &["--user", "daemon-reload"])?;
    let timer = format!("{SERVICE}.timer");
    run("systemctl", &["--user", "enable", "--now", &timer]).map(drop)
}

/// Fails if there is nothing to stop.
#[cfg(not(target_os = "macos"))]
fn stop(_: &Files) {
    let timer = format!("{SERVICE}.timer");
    let _ = run("systemctl", &["--user", "disable", "--now", &timer]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_as_numbers() {
        assert!(parse("0.10.0") > parse("0.9.9"));
        assert!(parse("1.0.0") > parse("0.99.0"));
        for not_a_version in ["1.2", "1.2.3.4", "1.2.3-rc1", "", "v1.2.3"] {
            assert_eq!(parse(not_a_version), None);
        }
    }

    #[test]
    fn only_a_release_of_kinescope_counts_as_the_latest() {
        assert_eq!(
            version_in(&format!("{RELEASES}/tag/v1.2.3")).as_deref(),
            Some("1.2.3")
        );
        for other in [
            "https://github.com/amxv/kinescope/releases",
            "https://github.com/amxv/kinescope/releases/tag/v1.2.3?x=1",
            "https://github.com/someone/kinescope/releases/tag/v1.2.3",
            "https://example.com/amxv/kinescope/releases/tag/v1.2.3",
        ] {
            assert_eq!(version_in(other), None, "{other}");
        }
    }
}
