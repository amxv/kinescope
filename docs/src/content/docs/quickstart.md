---
title: Quickstart
description: Install kine, record a screen and find out what happened on it.
order: 1
category: Start
---

kinescope records a screen and writes down what changed. The command is `kine`.

## 1. Install

```sh
curl -fsSL https://kinescope.ashray.xyz/install.sh | sh
```

This puts `kine` in `~/.local/bin`. You need a Mac with Apple silicon and macOS 15 or later, or Linux with X11 on x86-64. [Install and update](/docs/install) has the details.

**On a Mac**, the app you run `kine` in, such as Terminal, needs permission to record the screen. Turn it on in **System Settings → Privacy & Security → Screen & System Audio Recording**, then reopen that app.

**On Linux without a display**, start a virtual one and run everything below inside it:

```sh
xvfb-run -a -s "-screen 0 1280x800x24" bash
```

## 2. Record

```sh
kine record clip --seconds 10
```

Do something on the screen, such as opening a menu. After ten seconds you have a folder named `clip` with the video, pictures and a timeline. Without `--seconds`, press Ctrl-C to stop.

## 3. See what happened

```sh
kine show clip
```

```text
2.4s, 1280x800, 4 frames, 43 KB
   0.555  changed for 0.32s, 3 frames, 944x720 at 160,0
   0.833  FLICKER for 40 ms, 288x320 at 768,64
   0.873  settled, stills/000.873.png
```

This is a real recording of the menu on [the home page](/). Every line starts with the second at which something happened. The menu opened at 0.555. At 0.833 a part of the screen 288 pixels wide and 320 high, starting 768 from the left and 64 from the top, was different for 40 milliseconds and then exactly as before. That is a flicker.

## 4. Look at it

Get the moment as a picture, full size:

```sh
kine frame clip --at 0.84 flicker.png
```

Or get every still, one for each time the screen settled, on a single picture:

```sh
kine sheet clip overview.png
```

## 5. Turn it into a test

```sh
kine assert clip --no-flicker
```

It prints what it found. The exit status is 0 if there was no flicker and 3 if there was one, so a script or an agent can act on it.

## Next

- [Let your coding agent use kine](/docs/agents)
- [Check for flickers and slow changes](/docs/flickers)
- [All commands](/docs/commands)
