# AGENTS.md

kinescope records a screen or a web page and finds what changed, for agents that check their own work. The command is `kine`. This file covers how to build and test it, where things live and what to preserve.

## Commands

With Rust and `just` installed, these are all you need. rustup picks the pinned toolchain.

```sh
cargo build --release            # target/release/kine
just check                       # format, clippy for Linux and macOS, unit tests and license notices
just smoke                       # Linux: records a virtual display once
just smoke-browser               # records a page in a headless Chrome once
```

Linux also needs a C++ compiler, `nasm` and Xvfb: `sudo apt install build-essential just nasm xvfb`. A Mac needs the Xcode command line tools. CI runs `check` and `smoke` on Ubuntu, and the unit tests and a build on a Mac.

### On the maintainer's machines

Never compile on the Mac. In a cloud session, compile and test right there, with the commands above. Otherwise use the [boatparty](https://github.com/amxv/boatparty) sandbox. `boatparty.toml` installs what the sandbox needs.

```sh
boatparty run check
boatparty run smoke
boatparty run test               # the unit tests alone
boatparty run accuracy           # flicker detection against flashes at known times, about 5 minutes
```

Score only some scenes, and list what was reported wrongly, after a build:

```sh
boatparty run --sh 'cargo build --release --bins --examples && xvfb-run -a -s "-screen 0 1280x800x24" python3 bench/accuracy.py busy scroll --list'
```

Scenes are `flash`, `busy`, `stars`, `caret`, `move`, `slide`, `scroll`, `text` and `full`, drawn by `examples/pattern.rs`.

Score recordings of a page, in a headless Chrome that is on the `PATH` or in `CHROME`:

```sh
boatparty run --sh 'cargo build --release --bins && python3 bench/browser.py'
```

Compare with ffmpeg under Xvfb, one scene or all:

```sh
FFMPEG=/path/to/ffmpeg xvfb-run -a -s "-screen 0 1280x800x24" python3 bench/compare.py idle
```

Then put the numbers into `docs/src/data/measurements.ts`, from which the home page draws its charts, and into `docs/src/content/docs/measurements.md`.

### Mac binary

```sh
just build-macos                 # on Linux, needs clang and llvm: target/aarch64-apple-darwin/release/kine
```

It takes nothing from Apple. `scripts/macos-symbols.txt` lists what kine uses of macOS, and the linker names whatever is missing there.

### Try it in steno

steno contains the released kine that its `scripts/kine.sh` pins. To try another one, set `STENO_KINE` to its full path and run `just install` in the steno checkout. It restarts steno, so check first that the user isn't recording.

### Licenses and releases

After a change of `Cargo.lock` or the toolchain, run `boatparty run --sh 'just licenses'`. It writes `THIRD-PARTY-LICENSES.txt` and stops at a license that kinescope can't ship.

To release, follow `.agents/skills/release/SKILL.md`.

### Site

`docs/` is an Astro and [ZueDocs](https://github.com/amxv/zuedocs) site, served at kinescope.ashray.xyz.

```sh
just docs-dev                    # after `cd docs && bun install`
just docs-check                  # types, deployment rules, and a build that checks every link
```

A push to main that changes `docs/`, `skills/` or `CHANGELOG.md` deploys it through `.github/workflows/docs.yml`. Vercel deploys nothing by itself.

The screen on the home page (`docs/src/landing/`) is a real little app with a real bug, and `recorder.ts` finds it with a small copy of kine's idea. After a change there, record the page with kine too: it must still find that flicker. Nothing else may move over the menu, or it won't.

## Layout

- `src/main.rs`: arguments, and the text and exit statuses of every command.
- `src/clip.rs`: `timeline.json`, which every recorder writes, and `notes.json`, which an app that starts kine may add.
- `src/canvas.rs`: the last picture, and which tiles of a new one differ from it.
- `src/analyze.rs`: decides what happened. The only definition of an activity and of a flicker.
- `src/scroll.rs`: finds what scrolled, by the same rows of pixels further up or down.
- `src/microphone.rs`: the lines that switch the microphone, and which samples they silence. `src/macos/voice.rs` applies it to the Mac's sound.
- `src/pointer.rs`: when the pointer moved, and so what can be a mere reaction to it.
- `src/update.rs`: `upgrade` and `auto-update`. `docs/public/install.sh` does the installing, for both the first time and an upgrade. The site serves it, and every release carries its own copy.
- `src/picture.rs`: PNG files and contact sheets.
- `docs/src/content/docs/`: the documentation, with the clip format in `clip-format.md` and every option in `commands.md`.
- `skills/kinescope/`: what we teach agents that use kine. It is in every release.
- `src/browser/`: records a page through the browser's debugging connection. `socket.rs` is that connection, `page.rs` the text of a page and the names of places, `clicks.js` what listens for clicks on the page. `Film` in each system folder writes its video.
- `src/linux/`: X11 damage reports and shared memory, openh264 in software, and our own MP4 writer.
- `src/macos/`: ScreenCaptureKit and AVFoundation. `stream.rs` receives frames and sound, `movie.rs` writes and reads the video, `clicks.rs` listens for clicks, `mouse.rs` follows the pointer and `guard.rs` decides who may record.

## Contracts

- A quiet screen costs next to nothing. Wait for the system to report a change and never poll the picture. Only the pointer's place on a Mac is asked for all the time.
- `ready` is printed once the first frame is in. What happens after it is in the clip.
- `clip-format.md` in the docs describes every field. Raise `version` in the timeline only when a field goes away or changes its meaning.
- steno reads `timeline.json`, the `ready` and `complete` events and the arguments in its `ScreenRecorder.swift`, and writes the lines for `--control`. Change them together.
- A kine inside an app records only when that app started it. macOS lends an app's screen recording permission to every program in its bundle, so without `guard.rs` any program could record through steno.
- kine never triggers a permission prompt except the one for screen recording, and the microphone's when asked to record it.
- With `--browser`, kine only watches: it never changes the page, and scripts on it can't see kine. It connects only to the address it was given. Otherwise only `src/update.rs` uses the network, through curl, and only when the user asks for it. A kine inside an app never replaces itself.
- Never pass silently. What kine can't see goes into `unclear` or `ended_early`, and ends an assertion with status 4.
- Nothing said while the microphone is off may reach a file, however the recording ends. In doubt, `microphone.rs` decides for silence, and `microphone_off` tells what is silent in the video, not what was asked for.
- The recorder must not wait for slow work. Stills are compressed on another thread.

## Changing flicker detection

Run `accuracy` and `bench/browser.py` before and after, and put both in your report. A new rule needs a unit test and, if it is about real screens, a scene in `pattern.rs`. Finding a flash beside other activity and staying quiet while something scrolls pull in opposite directions, so check `busy` and `scroll` together.

## Traps

- A frame shows a pressed button although nothing is wrong. `clicks.js` therefore reports until when a press could be seen, which in a busy browser is long after the release, and whether the page itself changed the element. `bench/click.py` presses for a given time.
- Pictures from a browser can arrive out of order. `Page.screencastFrame` has the time of each, go by that.
- macOS tells how long ago the pointer last moved, but learns it seconds late. `mouse.rs` therefore asks where it is.
- Never run `auto-update on` to test it: it registers a job with the system. `tests/update.rs` does it with a pretended network and scheduler.
- `nasm` must be on the PATH for the Linux build. Without it openh264 builds without its fast code and says nothing.
- A Mac test needs an app with permission to record. Test recordings hold whatever is on the user's screen: work with positions and times, don't open the pictures unless the user agrees, and delete them afterwards.
