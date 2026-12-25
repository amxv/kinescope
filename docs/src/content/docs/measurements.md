---
title: Measurements
description: What recording costs, how many flickers kine finds, and how to repeat both.
order: 11
category: Reference
---

## What recording costs

A virtual display of 1280 by 800 on Linux, on an Intel Skylake-U laptop without a usable GPU, 10 seconds each. CPU is in percent of one core.

| Screen | | kine | ffmpeg, 60 fps | ffmpeg, 30 fps |
|---|---|---|---|---|
| Nothing happens | CPU | 0.3 | 63.3 | 31.7 |
| | Frames | 1 | 600 | 300 |
| A caret blinks | CPU | 1.6 | 63.6 | 31.9 |
| | Frames | 21 | 600 | 300 |
| A small square moves, 60 fps | CPU | 19.0 | 63.6 | 32.0 |
| | Frames | 588 | 600 | 300 |
| Every pixel changes, 60 fps | CPU | 115.5 | 78.1 | 40.4 |
| | Frames | 570 | 600 | 300 |

- ffmpeg used `x11grab` and `libx264` with the `ultrafast` preset. The charts on [the home page](/) show it at 60 fps, the most that kine records there.
- kine used 32 to 71 MB of memory and ffmpeg 71 to 72 MB.
- The two don't use the same quality setting, so comparing file sizes would not be fair.
- When everything moves, kine costs more. It encodes in software and has nothing to skip.

On a Mac with Apple silicon, recording took 8 to 12 percent of one core on a mostly quiet display of 2880 by 1800, about 40 percent on a display of 1920 by 1080 with a constant animation, and 50 MB of memory.

## What it finds

A test program drew flashes at known times, and kine had to find them. A false alarm is anything it reported that the program didn't draw.

| Screen | Length of the flashes | Found | False alarms |
|---|---|---|---|
| Linux, nothing else moves | 4 to 100 ms | 240 of 240 | 0 |
| Linux, touching streaming text | 17 to 100 ms | 160 of 160 | 0 |
| Linux, over 90 drifting dots | 17 to 100 ms | 160 of 160 | 7 |
| Linux, scrolling at four speeds | no flashes | | 0 |
| Linux, text pushed on as with a trackpad, at four speeds | no flashes | | 0 |
| Linux, words sliding at three speeds, 20 frames a second | no flashes | | 0 |
| Mac in normal use, two displays | 33 to 100 ms | 180 of 180 | not known |
| Mac in normal use, two displays | 17 ms | 57 of 60 | not known |

In a headless Chrome on Linux, on a page of 1280 by 720 with a menu that flashed:

| Page | Length of the flashes | Found, with the menu's name | False alarms |
|---|---|---|---|
| Nothing else moves | 17 to 100 ms | 120 of 120 | 0 |
| Beside a spinner | 17 to 100 ms | 120 of 120 | 0 |
| While the page scrolls | 17 to 100 ms | 120 of 120 | 0 |
| In front of a background that changes as a whole | 17 to 100 ms | 0 of 120 | 0 |

For all flashes that it missed, kine said that it can't tell.

kine used 1 percent of a core on a page where nothing happened, and 35 to 50 percent beside the spinner and while scrolling, because every picture comes compressed.

On a Mac in use nobody knows how much really flickered, so what kine reported beside the test flashes was not scored.

## Repeat it

Both programs are in the [repository](https://github.com/amxv/kinescope). They need Linux, `xvfb-run`, and for the comparison a copy of ffmpeg:

```sh
just accuracy
python3 bench/browser.py
FFMPEG=/path/to/ffmpeg xvfb-run -a -s "-screen 0 1280x800x24" python3 bench/compare.py
```
