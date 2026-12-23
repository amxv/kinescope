# omnioculars

Record a screen so an agent can check its own work: what changed, when, where, and whether anything flickered.

This is a prototype. It records X11 displays on Linux, including virtual ones.

```sh
omni record clip --seconds 10          # video.mp4, timeline.json and a still each time the screen settles
omni record clip --until-still 2       # stop once nothing has changed for 2 seconds
omni record clip --events              # print `ready` before and `complete` after, stop with Ctrl-C
omni show clip                         # what happened, on one timeline
omni frame clip --at 4.08 flash.png    # one moment as a picture
omni assert clip --no-flicker          # exit status 0 if true, 3 if false
omni assert clip --settles-within 0.4
```

## How it works

omni sleeps until the X server reports damage, copies only the damaged area, compares it in tiles of 16 by 16 pixels and encodes a frame only if something really changed. A screen that stands still costs nothing, and frame times are the real ones.

A flicker is a connected region that changes and returns to exactly what it was, all at once, within 120 ms.

`timeline.json` is the format other recorders should share. `started_at` is Unix time, to line a clip up with logs.

## Measured

1280 by 800 on an Intel Skylake-U laptop with 4 threads, no GPU, 10 seconds each. CPU is percent of one core.

| Screen | omni | ffmpeg 60 fps, ultrafast | ffmpeg 30 fps, ultrafast |
|---|---|---|---|
| Idle | 0.3 | 63.8 | 31.7 |
| Blinking caret | 1.5 | 63.9 | 31.8 |
| Small moving square, 60 fps | 20.2 | 63.9 | 32.3 |
| Every pixel changing, 60 fps | 107.6 | 78.7 | 40.7 |

Peak memory was 32 to 64 MB, against 71 to 77 MB. The two encoders do not use the same quality setting, so file sizes are not a fair comparison.

Flicker detection found 240 of 240 flashes of 4 to 100 ms on a still screen, and 8 of 8 in Chrome beside streaming text. Lengths under one frame are reported as up to 17 ms.

Repeat both under Xvfb with `bench/accuracy.py` and `bench/compare.py` (which needs `FFMPEG=/path/to/ffmpeg`).

## Known limits

- A small object that jumps slightly further than its own width every frame can be reported as flicker.
- Full-screen motion costs more than ffmpeg. The time goes into software encoding.
- The pointer is not drawn.
- No macOS, Wayland, audio, single windows or zooms yet.
- If omni is killed with SIGKILL, the video is not finished and cannot be read.

## Build

`nasm` must be on the PATH. Without it the encoder builds without its fast code and says nothing.

```sh
cargo build --release
```
