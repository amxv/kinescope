# AGENTS.md

kinescope records a screen and finds what changed, for agents that check their own work. The command is `kine`. This file covers how to build and test it, where things live and what to preserve.

## Commands

Compile on the boatparty sandbox, never on the Mac. `boatparty.toml` installs what the sandbox needs.

```sh
boatparty run check              # clippy for Linux and macOS, and the unit tests
boatparty run test               # the unit tests alone
boatparty run accuracy           # flicker detection against flashes at known times, about 5 minutes
```

Score only some scenes, and list what was reported wrongly, after a build:

```sh
boatparty run --sh 'cargo build --release --bins --examples && xvfb-run -a -s "-screen 0 1280x800x24" python3 bench/accuracy.py busy scroll --list'
```

Scenes are `flash`, `busy`, `stars`, `caret`, `move`, `scroll` and `full`, drawn by `examples/pattern.rs`.

Compare with ffmpeg under Xvfb, one scene or all:

```sh
FFMPEG=/path/to/ffmpeg xvfb-run -a -s "-screen 0 1280x800x24" python3 bench/compare.py idle
```

### Mac binary

```sh
scripts/send-macos-sdk.sh        # on the Mac, once per sandbox
boatparty run mac
mkdir -p target/mac && boatparty fetch target/aarch64-apple-darwin/release/kine target/mac/
```

### Try it in steno

steno's build copies `../kinescope/target/mac/kine` into its bundle, so keep both checkouts side by side. Set `STENO_KINE` to use another binary. After fetching a new one, run `just install` in the steno checkout. It restarts steno, so check first that the user isn't recording.

## Layout

- `src/main.rs`: arguments, and the text and exit statuses of every command.
- `src/clip.rs`: `timeline.json`, which every recorder writes, and `notes.json`, which an app that starts kine may add.
- `src/canvas.rs`: the last picture, and which tiles of a new one differ from it.
- `src/analyze.rs`: decides what happened. The only definition of an activity and of a flicker.
- `src/picture.rs`: PNG files and contact sheets.
- `src/linux/`: X11 damage reports and shared memory, openh264 in software, and our own MP4 writer.
- `src/macos/`: ScreenCaptureKit and AVFoundation. `stream.rs` receives frames and sound, `movie.rs` writes and reads the video, `clicks.rs` listens for clicks and `guard.rs` decides who may record.

## Contracts

- A quiet screen costs nothing. Wait for the system to report a change and never poll the picture.
- `ready` is printed once the first frame is in. What happens after it is in the clip.
- steno reads `timeline.json`, the `ready` and `complete` events and the arguments in its `ScreenRecorder.swift`. Change them together.
- A kine inside an app records only when that app started it. macOS lends an app's screen recording permission to every program in its bundle, so without `guard.rs` any program could record through steno.
- kine never triggers a permission prompt except the one for screen recording, and the microphone's when asked to record it.
- The recorder must not wait for slow work. Stills are compressed on another thread.

## Changing flicker detection

Run `accuracy` before and after, and put both in your report. A new rule needs a unit test and, if it is about real screens, a scene in `pattern.rs`. Finding a flash beside other activity and staying quiet while something scrolls pull in opposite directions, so check `busy` and `scroll` together.

## Traps

- `nasm` must be on the PATH for the Linux build. Without it openh264 builds without its fast code and says nothing.
- A Mac test needs an app with permission to record. Test recordings hold whatever is on the user's screen: work with positions and times, don't open the pictures unless the user agrees, and delete them afterwards.
