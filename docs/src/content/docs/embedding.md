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
