---
title: On a Mac
description: Permissions, displays, sound and clicks.
order: 7
category: Guides
---

## Permission to record the screen

macOS gives this permission to the app that starts `kine`: Terminal, your editor, or the app your agent runs in. Turn it on in **System Settings → Privacy & Security → Screen & System Audio Recording** and reopen that app. macOS may ask you to confirm it again from time to time.

If kine says that the app may not record the screen, this is what is missing. Trying again doesn't help until it is allowed.

## Choose a display

By default kine records the display that the pointer is on. To record another one:

```sh
kine displays
kine record clip --display 2
```

Use the number that `kine displays` prints first in each line.

To take along whichever display you are working on:

```sh
kine record clip --follow
```

When the pointer has been on another display for a quarter of a second, the video goes on with that one. The size of the video stays that of the first display, and another one is fitted into it. `kine show` says when it changed.

## Sound

```sh
kine record clip --system-audio --microphone
```

Each gets a track of its own in the video, in the order that `audio` in the timeline names. macOS asks for the microphone the first time. kine starts to record once you have answered.

An app that starts kine can [switch the microphone off and on](/docs/embedding#switch-the-microphone) while it records.

## Clicks

If the app that runs kine may already watch input, the timeline also says when and where you clicked. kine never asks for that permission. It doesn't record what you type.

## The pointer

The pointer is not in the video. It would count as a change everywhere it goes.

## Show your agent what you mean

[steno](https://steno.ashray.xyz), a dictation app for the Mac, has kine inside. Press fn and Shift, show the problem and talk, then tap fn. The clip, your words and the names of what you clicked are on your clipboard, ready for your agent's chat.
