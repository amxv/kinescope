---
title: Commands
description: Every command and option of kine.
order: 9
category: Reference
---

`kine --help` and `kine COMMAND --help` say the same in short.

## kine record

```sh
kine record [CLIP] [OPTIONS]
```

Records a display, or a page in a browser, into the folder `CLIP`, which must not exist yet. Without a name, kine makes a folder in the temporary directory and prints its path when it is done.

| Option | Meaning |
|---|---|
| `--seconds N` | Stop after N seconds. Without it, stop with Ctrl-C. |
| `--until-still N` | Stop once nothing has changed for N seconds. |
| `--events` | Print a line of JSON when the recording is `ready` and when it is `complete`. |
| `--browser ADDRESS` | Record a page instead of a display: the port, `http://` or `ws://` address of a Chromium browser's debugging connection. See [Record a page](/docs/browsers). |
| `--page TEXT` | With `--browser`: which page, by a part of its address or title. By default the only visible one. |
| `--display ID` | Record this display from `kine displays`. By default the one with the pointer on a Mac, and `$DISPLAY` on Linux. |
| `--follow` | Mac only: when the pointer moves to another display, go on with that one. |
| `--max-fps N` | Capture at most N frames in a second, from 1 to 240. By default 60 on Linux, and as many as the display shows on a Mac. |
| `--stop-with-parent` | Stop when the program that started kine ends. |
| `--system-audio` | Mac only: also record what the computer plays. |
| `--microphone` | Mac only: also record the microphone. |
| `--exclude PID` | Mac only: leave out the windows of this process. |

Fewer frames per second save work, but a flicker shorter than the time between two frames can be missed.

## kine displays

Lists the displays that can be recorded. Each line starts with the ID for `--display`.

## kine show

```sh
kine show CLIP [--json]
```

Prints what happened, in the order of time:

| Line | Meaning |
|---|---|
| `changed for 0.32s, 3 frames, 944x720 at 160,0` | The screen kept changing from here on for 0.32 seconds, in this part of it |
| `FLICKER for 40 ms, 288x320 at 768,64` | This part changed and was exactly as before 40 ms later |
| `settled, stills/000.873.png` | The screen was quiet, and this is what it showed |
| `shows display 1 from here on, 1728x1080 at 96,0` | The recording went along to another display, which fills this part of the video |
| `click at 540,310` | A click, on a Mac and if permitted |
| `clicked button "Save" (button#save)` | A click on a recorded page |
| `went to https://…` | The recorded page went to another address |
| `said:`, `clicked` | What an app added with [notes.json](/docs/clip-format#notesjson) |

On a recorded page, the element comes before the place: `FLICKER for 17 ms, menu "Options" (ul.menu), 256x96 at 32,128`.

`--json` prints the content of `timeline.json` on one line.

## kine page

```sh
kine page CLIP [--at SECONDS] [--json]
```

Prints what was on a recorded page as text: the role, name, tag and place of every element that has a role or a name. It shows the last quiet moment up to that second, by default the end.

## kine frame

```sh
kine frame CLIP --at SECONDS PICTURE.png
```

Saves what the screen showed at that second, in full size. It works on the system that made the recording.

## kine sheet

```sh
kine sheet CLIP PICTURE.png
```

Puts the stills on one picture and prints their times, from the top left. If there are more than 20, it takes 20 spread over the clip.

## kine assert

```sh
kine assert CLIP [--no-flicker] [--settles-within SECONDS]
```

| Option | True if |
|---|---|
| `--no-flicker` | Nothing flickered |
| `--settles-within N` | No activity took longer than N seconds |

With both, both must be true. It prints one line for everything that was not.

## kine upgrade

Replaces this kine with the latest release. `--check` only says whether there is one.

## kine auto-update

`on`, `off` or `status`. When it is on, the system runs `kine upgrade` once a day. See [Install and update](/docs/install#update).

## Exit status

| Status | Meaning |
|---|---|
| 0 | It worked, or the assertion is true |
| 1 | An error. The reason is on stderr. |
| 2 | An unknown command or option |
| 3 | The assertion is false |
