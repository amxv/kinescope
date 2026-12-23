//! Upgrades and the schedule, with a network and a system scheduler that only pretend.
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const TARGET: &str = if cfg!(target_os = "macos") {
    "aarch64-apple-darwin"
} else {
    "x86_64-unknown-linux-gnu"
};

struct Machine(PathBuf);

impl Machine {
    /// A home with kine in `folder`, and a release whose kine is a script.
    fn new(test: &str, folder: &str, latest: &str) -> Self {
        let root = std::env::temp_dir().join(format!("kine-update-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let machine = Self(root);
        for part in ["bin", "release", "home", folder] {
            fs::create_dir_all(machine.0.join(part)).unwrap();
        }
        fs::copy(
            env!("CARGO_BIN_EXE_kine"),
            machine.0.join(folder).join("kine"),
        )
        .unwrap();
        let name = format!("kinescope-{TARGET}");
        let release = machine.0.join("release");
        fs::create_dir(release.join(&name)).unwrap();
        machine.script(
            &format!("release/{name}/kine"),
            &format!("echo 'kine {latest}'"),
        );
        let pack = format!(
            "cd '{}' && tar -czf {name}.tar.gz {name} && \
             (sha256sum {name}.tar.gz 2>/dev/null || shasum -a 256 {name}.tar.gz) > {name}.tar.gz.sha256",
            release.display()
        );
        assert!(
            Command::new("sh")
                .args(["-c", &pack])
                .status()
                .unwrap()
                .success()
        );
        fs::copy(
            concat!(env!("CARGO_MANIFEST_DIR"), "/docs/public/install.sh"),
            release.join("install.sh"),
        )
        .unwrap();
        machine.script(
            "bin/curl",
            &format!(
                r#"echo "$*" >> '{root}/calls'
output=/dev/stdout
while [ $# -gt 0 ]; do
  case "$1" in -o) output="$2"; shift ;; https://*) url="$1" ;; esac
  shift
done
case "$url" in
  */releases/latest) printf %s https://github.com/amxv/kinescope/releases/tag/v{latest} ;;
  */releases/download/v{latest}/*) cat "{root}/release/${{url##*/}}" > "$output" ;;
  *) exit 22 ;;
esac"#,
                root = machine.0.display()
            ),
        );
        for scheduler in ["launchctl", "systemctl"] {
            machine.script(
                &format!("bin/{scheduler}"),
                &format!("echo \"{scheduler} $*\" >> '{}/calls'", machine.0.display()),
            );
        }
        machine
    }

    fn script(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::write(&path, format!("#!/bin/sh\n{text}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn command(&self, program: impl AsRef<Path>, args: &[&str]) -> Output {
        Command::new(self.0.join(program))
            .args(args)
            .env("HOME", self.0.join("home"))
            .env_remove("XDG_CONFIG_HOME")
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", self.0.join("bin").display()),
            )
            .output()
            .unwrap()
    }

    fn calls(&self) -> String {
        fs::read_to_string(self.0.join("calls")).unwrap_or_default()
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn said(output: &Output) -> String {
    String::from_utf8_lossy(&[&output.stdout[..], &output.stderr].concat()).into_owned()
}

#[test]
fn upgrade_replaces_kine_where_it_is() {
    let machine = Machine::new("upgrade", "some tools", "99.0.1");
    let kine = "some tools/kine";
    let check = machine.command(kine, &["upgrade", "--check"]);
    assert!(
        check.status.success() && said(&check).contains("99.0.1 is available"),
        "{}",
        said(&check)
    );
    assert_eq!(
        said(&machine.command(kine, &["--version"])),
        concat!("kine ", env!("CARGO_PKG_VERSION"), "\n")
    );
    let upgrade = machine.command(kine, &["upgrade"]);
    assert!(upgrade.status.success(), "{}", said(&upgrade));
    assert_eq!(
        said(&machine.command(kine, &["--version"])),
        "kine 99.0.1\n"
    );
    assert_eq!(
        fs::read_dir(machine.0.join("some tools")).unwrap().count(),
        1,
        "nothing is left behind"
    );
}

#[test]
fn a_current_kine_downloads_nothing() {
    let machine = Machine::new("current", "tools", env!("CARGO_PKG_VERSION"));
    let upgrade = machine.command("tools/kine", &["upgrade"]);
    assert!(
        upgrade.status.success() && said(&upgrade).contains("is the latest"),
        "{}",
        said(&upgrade)
    );
    assert!(!machine.calls().contains("/download/"));
}

#[test]
fn a_damaged_download_changes_nothing() {
    let machine = Machine::new("damaged", "tools", "99.0.1");
    fs::write(
        machine
            .0
            .join(format!("release/kinescope-{TARGET}.tar.gz.sha256")),
        format!("{}  kinescope-{TARGET}.tar.gz\n", "0".repeat(64)),
    )
    .unwrap();
    let upgrade = machine.command("tools/kine", &["upgrade"]);
    assert!(
        !upgrade.status.success() && said(&upgrade).contains("damaged"),
        "{}",
        said(&upgrade)
    );
    assert_eq!(
        said(&machine.command("tools/kine", &["--version"])),
        concat!("kine ", env!("CARGO_PKG_VERSION"), "\n")
    );
}

#[test]
fn an_app_updates_its_own_kine() {
    let machine = Machine::new("app", "Some.app/Contents/Helpers", "99.0.1");
    for args in [&["upgrade"][..], &["auto-update", "on"]] {
        let refused = machine.command("Some.app/Contents/Helpers/kine", args);
        assert!(
            !refused.status.success() && said(&refused).contains("belongs to Some"),
            "{}",
            said(&refused)
        );
    }
    assert_eq!(machine.calls(), "");
}

#[test]
fn the_installer_starts_from_nothing() {
    let machine = Machine::new("install", "tools", "99.0.1");
    let install = machine.command("release/install.sh", &[]);
    assert!(
        install.status.success() && said(&install).contains("PATH"),
        "{}",
        said(&install)
    );
    assert_eq!(
        said(&machine.command("home/.local/bin/kine", &["--version"])),
        "kine 99.0.1\n"
    );
    assert!(
        !machine
            .command("release/install.sh", &["--version", "1.0.0"])
            .status
            .success()
    );
}

#[test]
fn automatic_updates_are_off_until_asked_for() {
    let machine = Machine::new("auto", "some & tools", "99.0.1");
    let auto = |action| {
        let output = machine.command("some & tools/kine", &["auto-update", action]);
        assert!(output.status.success(), "{}", said(&output));
        said(&output)
    };
    let files = || {
        let folder = if cfg!(target_os = "macos") {
            "home/Library/LaunchAgents"
        } else {
            "home/.config/systemd/user"
        };
        fs::read_dir(machine.0.join(folder)).map_or(vec![], |d| {
            d.map(|f| fs::read_to_string(f.unwrap().path()).unwrap())
                .collect()
        })
    };
    assert!(auto("status").contains("off") && files().is_empty());
    auto("on");
    assert!(auto("status").contains("on"));
    let text = files().concat();
    assert!(text.contains("upgrade"), "{text}");
    if cfg!(target_os = "macos") {
        assert!(
            text.contains("some &amp; tools/kine</string>") && text.contains("86400"),
            "{text}"
        );
        assert!(machine.calls().contains("launchctl bootstrap gui/"));
    } else {
        assert!(
            text.contains("some & tools/kine\" upgrade") && text.contains("OnCalendar=daily"),
            "{text}"
        );
        assert!(machine.calls().contains("systemctl --user enable --now"));
    }
    auto("off");
    assert!(auto("status").contains("off") && files().is_empty());
}
