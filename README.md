# kinescope

Record a screen so an agent can check its own work: what changed, when, where, and whether anything flickered.

This is a prototype. It records Mac displays, and X11 displays on Linux, including virtual ones.

```sh
kine displays                          # what can be recorded
kine record clip --seconds 10          # video.mp4, timeline.json and a still each time the screen settles
kine record clip --until-still 2       # stop once nothing has changed for 2 seconds
kine record clip --system-audio --microphone   # with sound, on a Mac
kine record clip --events              # print `ready` before and `complete` after, stop with Ctrl-C
kine show clip                         # what happened, on one timeline
kine frame clip --at 4.08 flash.png    # one moment as a picture
kine assert clip --no-flicker          # exit status 0 if true, 3 if false
kine assert clip --settles-within 0.4
```

## How it works

kine sleeps until the system reports a change, reads only the changed area, compares it in tiles of 16 by 16 pixels and saves a frame only if something really changed. Frame times are the real ones.

- **Linux** (`src/linux`): X11 damage reports, shared memory and openh264 in software.
- **Mac** (`src/macos`): ScreenCaptureKit, which names the changed areas, and the hardware encoder. System audio and the microphone are separate tracks. The pointer is left out of the picture, because it would count as a change everywhere it goes.
- **Shared**: `canvas.rs` compares tiles, `analyze.rs` decides what happened and `clip.rs` defines `timeline.json`, the format every recorder writes. `started_at` in it is Unix time, to line a clip up with logs.

A flicker is a group of tiles that change and return to exactly what they were within 150 ms. `analyze.rs` rules out what looks the same but is movement: things that slide, jump or scroll. Constant small animations, such as drifting dots, are counted in `animated` and not listed, unless something stands out from them.

## Measured

1280 by 800 on an Intel Skylake-U laptop with 4 threads, no GPU, 10 seconds each. CPU is percent of one core.

| Screen | kine | ffmpeg 60 fps, ultrafast | ffmpeg 30 fps, ultrafast |
|---|---|---|---|
| Idle | 0.3 | 63.8 | 31.7 |
| Blinking caret | 1.5 | 63.9 | 31.8 |
| Small moving square, 60 fps | 20.2 | 63.9 | 32.3 |
| Every pixel changing, 60 fps | 107.6 | 78.7 | 40.7 |

Peak memory was 32 to 64 MB, against 71 to 77 MB. The two encoders do not use the same quality setting, so file sizes are not a fair comparison.

Flicker detection, with flashes at known times:

| Scene | Found | False |
|---|---|---|
| Linux: still screen, 4 to 100 ms | 240 of 240 | 0 |
| Linux: touching streaming text, 17 to 100 ms | 159 of 160 | 0 |
| Linux: over 90 drifting dots, 17 to 100 ms | 160 of 160 | 5 |
| Linux: scrolling at four speeds, no flashes | | 0 |
| Mac in normal use, two displays, 33 to 100 ms | 180 of 180 | not known |
| Mac in normal use, two displays, 17 ms | 57 of 60 | not known |

On a Mac in use nobody knows how much really flickered, so what it reported beside the test flashes was not scored.

On an M1 MacBook Air, recording took 8 to 12 percent of one core on a mostly quiet 2880 by 1800 display and about 40 percent on a 1920 by 1080 display with a constant animation, and 50 MB of memory. Sound and picture were within about 50 ms.

Repeat the Linux scores with `boatparty run accuracy`, and the comparison under Xvfb with `bench/compare.py`, which needs `FFMPEG=/path/to/ffmpeg`.

## Known limits

- Full-screen motion on Linux costs more than ffmpeg. The time goes into software encoding.
- The pointer is not drawn, and there are no zooms, single windows, Wayland or Windows yet. Audio is recorded only on a Mac.
- Clicks are noted only if the app that runs kine may already listen to input. kine never asks. This has not been tried yet.
- A recording that is killed keeps its video on a Mac, except the last seconds, but has no timeline. On Linux it cannot be read.
- `kine frame` reads clips on the system that recorded them. Stills and `timeline.json` can be read anywhere.
- An app that contains kine lends it its screen recording permission, also when another program starts it. Such an app must make sure that only it can.

## Build

Compile on the boatparty sandbox, not on a Mac:

```sh
boatparty run check
scripts/send-macos-sdk.sh        # once per sandbox
boatparty run mac
mkdir -p target/mac && boatparty fetch target/aarch64-apple-darwin/release/kine target/mac/
```

`nasm` must be on the PATH for the Linux build. Without it the encoder builds without its fast code and says nothing.
