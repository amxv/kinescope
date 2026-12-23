# Changelog

## 0.1.1 (2026-12-23)

The first public version. It records and reads clips exactly as 0.1.0 does.

- Build from source with plain Cargo on Linux and on a Mac. `AGENTS.md` lists what each system needs.

## 0.1.0 (2026-12-23)

The first version.

- Record a display with `kine record`: on a Mac with Apple silicon, or X11 on Linux, including virtual displays.
- Record system audio and the microphone on separate tracks, on a Mac.
- See what changed, what flickered and when the screen settled with `kine show`.
- Look at one moment with `kine frame`, or at all stills on one picture with `kine sheet`.
- Test a clip with `kine assert`: `--no-flicker` and `--settles-within`.
- Drive a recording from a program with `--events`, `--until-still`, `--exclude` and `--stop-with-parent`.
