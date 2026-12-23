# Changelog

## 0.1.2 (2026-12-23)

- Record whichever display you are working on: with `--follow` on a Mac, the video goes along when the pointer moves to another display. `displays` in the timeline says which one it shows from when on.
- Recordings on a Mac start in about half the time.
- An error while recording on a Mac ends the clip there instead of losing it.

## 0.1.1 (2026-12-23)

The first public version. It records and reads clips exactly as 0.1.0 does.

- Install with one command, see the README.
- Install the latest version over the current one with `kine upgrade`, or only look for it with `--check`.
- Turn on daily updates with `kine auto-update on`. They are off unless you do. A kine that belongs to an app is updated with that app.

## 0.1.0 (2026-12-23)

The first version.

- Record a display with `kine record`: on a Mac with Apple silicon, or X11 on Linux, including virtual displays.
- Record system audio and the microphone on separate tracks, on a Mac.
- See what changed, what flickered and when the screen settled with `kine show`.
- Look at one moment with `kine frame`, or at all stills on one picture with `kine sheet`.
- Test a clip with `kine assert`: `--no-flicker` and `--settles-within`.
- Drive a recording from a program with `--events`, `--until-still`, `--exclude` and `--stop-with-parent`.
