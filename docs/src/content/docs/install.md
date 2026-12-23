---
title: Install and update
description: Requirements, where kine goes, updates, and how to remove it.
order: 2
category: Start
---

## Requirements

| System | Needs |
|---|---|
| Mac with Apple silicon | macOS 15 or later, and permission to record the screen for the app you run `kine` in |
| Linux on x86-64 | glibc 2.39 or later, as in Ubuntu 24.04, and an X11 display with the DAMAGE extension. Xvfb has it. |

Intel Macs, Windows, Linux on ARM and Wayland are not supported yet. Under a Wayland desktop you can still record a virtual X11 display.

## Install

```sh
curl -fsSL https://kinescope.ashray.xyz/install.sh | sh
```

The script downloads the latest [release](https://github.com/amxv/kinescope/releases), checks it against its SHA-256 and puts `kine` in `~/.local/bin`. It tells you if that folder is not on your PATH.

Choose another folder or a certain version:

```sh
curl -fsSL https://kinescope.ashray.xyz/install.sh | sh -s -- --dir ~/bin --version 0.1.2
```

If you unpack an archive from the releases yourself on a Mac, macOS blocks a copy that a browser downloaded, because it is not notarized. Run `xattr -d com.apple.quarantine kine` once.

## Update

```sh
kine upgrade --check     # is there a newer version?
kine upgrade             # install it over this one
```

To have that done once a day:

```sh
kine auto-update on
kine auto-update status
kine auto-update off
```

This is off unless you turn it on. It adds a daily job for your user, with launchd on a Mac and a systemd timer on Linux. kine itself never keeps running in the background.

A kine that is part of an app, such as the one in [steno](https://steno.ashray.xyz), is updated with that app and refuses these commands.

## Build from source

With [Rust](https://rustup.rs) installed:

```sh
git clone https://github.com/amxv/kinescope
cd kinescope
cargo build --release     # target/release/kine
```

Linux also needs a C++ compiler and `nasm`. Without `nasm` the build works, but recording is slow. A Mac needs the Xcode command line tools. [AGENTS.md](https://github.com/amxv/kinescope/blob/main/AGENTS.md) has the rest.

## Remove

```sh
kine auto-update off
rm ~/.local/bin/kine
```

Your clips are ordinary folders and stay where they are.
