---
title: Put kine in your own app
description: Start, follow and stop a recording from another program.
order: 8
category: Guides
---

kine is one program without dependencies, so an app can carry it along and start it when somebody wants to record. [steno](https://github.com/amxv/steno) does this. Its [ScreenRecorder.swift](https://github.com/amxv/steno/blob/main/Sources/Steno/ScreenRecorder.swift) is a complete example.

## Start and follow it

```sh
kine record /path/to/clip --events --stop-with-parent --seconds 1200
```

kine prints one line of JSON for each event:

```json
{"clip":"/path/to/clip","event":"ready"}
{"clip":"/path/to/clip","event":"complete"}
```

- **`ready`**: the first frame is in. Show your recording indicator now.
- **`complete`**: every file is written, and you can read the clip.

If something goes wrong, kine writes the reason to stderr, exits with status 1 and leaves no folder behind.

## Stop it

Send SIGINT or SIGTERM and wait for `complete`. With `--stop-with-parent`, kine also finishes the clip when your app ends or crashes.

## Switch the microphone

With `--control`, kine reads lines from stdin while it records with `--microphone`:

```text
microphone off 812345.250
microphone on 812349.875
```

The number is the moment of the click in seconds on the Mac's host clock, which `CMClockGetTime(CMClockGetHostTimeClock())` and `ProcessInfo.systemUptime` tell. End each line with a line break and send it at once.

- **While it is off, the track is silent.** It doesn't stop, so sound and picture stay together. The cut is at the exact moment, not at the one when the line arrived. The sound of the computer goes on.
- **Nothing said while it is off gets into a file,** also when the recording ends before it is on again. kine encodes sound 0.1 seconds late, so that a line still counts for sound from before it arrived. A line that comes later than that can't undo what is already in the video. It counts from the first sound that still waits.
- **The timeline says when it was off**, as [`microphone_off`](/docs/clip-format#timelinejson). These are the times that are silent in the video, also if a line came too late.
- An `off` that lies in the future counts from now. Lines that kine doesn't know are ignored. It says both on stderr.

The end of stdin changes nothing: the recording goes on, and a microphone that is off stays off. `--control` without `--microphone` does nothing.

## Go along to another display

On a Mac, `--follow` records whichever display the pointer is on. [`displays`](/docs/clip-format#timelinejson) in the timeline says which one the video shows from when on, and where in the picture it is.

## Leave your own windows out

On a Mac, `--exclude PID` keeps the windows of a process out of the picture, such as your recording indicator. That process needs a window on the screen when the recording starts.

## In a Mac app

Put `kine` in `Contents/Helpers`, sign it with an identifier of its own before you sign the app, and start it from your main program. The permission to record the screen is then your app's.

macOS lends that permission to every program in your app's bundle, whoever starts it. So that nobody can record through your app, a kine inside an app records only when a program in that app's `Contents/MacOS` started it. It also refuses to update itself.

## Add what you know

Write a `notes.json` into the finished clip with what people said or the names of what they clicked. `kine show` puts it on the same timeline. The [clip format](/docs/clip-format#notesjson) describes it.

## License

kine is under the Apache License 2.0. Ship the `LICENSE` and `THIRD-PARTY-LICENSES.txt` from its archive with your app. Pin a version and its checksum.
