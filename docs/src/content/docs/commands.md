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
| `--until-still N` | Stop once nothing has changed for N seconds. A caret that blinks doesn't count. |
| `--events` | Print a line of JSON when the recording is `ready` and when it is `complete`. |
| `--browser ADDRESS` | Record a page instead of a display: the port, `http://` or `ws://` address of a Chromium browser's debugging connection. See [Record a page](/docs/browsers). |
| `--page TEXT` | With `--browser`: which page, by a part of its address or title. By default the only visible one. |
| `--display ID` | Record this display from `kine displays`. By default the one with the pointer on a Mac, and `$DISPLAY` on Linux. |
| `--follow` | Mac only: when the pointer moves to another display, go on with that one. |
| `--max-fps N` | Capture at most N frames in a second, from 1 to 240. By default 60 on Linux, and as many as the display shows on a Mac. |
| `--stop-with-parent` | Stop when the program that started kine ends. |
| `--system-audio` | Mac only: also record what the computer plays. |
| `--microphone` | Mac only: also record the microphone. |
| `--control` | Read lines on stdin that switch the microphone off and on. See [Put kine in your own app](/docs/embedding#switch-the-microphone). |
| `--exclude PID` | Mac only: leave out the windows of this process. |

Fewer frames per second save work, but a flicker shorter than the time between two frames can be missed.

## kine check

```sh
kine check [CLIP] [OPTIONS] -- COMMAND
```

Records what a command does, and says whether anything flickered. It starts the command once the first picture is in, waits until it is done and nothing has changed for a second, and prints the same as [`kine show`](#kine-show), then what is wrong, and the folder of the clip.

```sh
kine check --browser 9222 -- agent-browser click "#options"
```

| Option | Meaning |
|---|---|
| `--browser ADDRESS`, `--page TEXT`, `--display ID` | What to record, as for [`kine record`](#kine-record) |
| `--settles-within N` | Also test that no activity took longer than N seconds |
| `--repeat N` | Do it N times, with a clip for each. If any run flickered, the result is false. |
| `--until-still N` | How long it must be quiet at the end. By default 1 second. |
| `--seconds N` | Stop after N seconds in any case. By default 20. A command that isn't done by then is stopped. |

The [exit status](#exit-status) is the same as for `kine assert`. It is 4 also if the command changed nothing that can be seen, and 1 if the command failed. What the command prints goes to stderr.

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
| `looked pressed for 60 ms, button "Save"` | A button on a page showed its pressed look during a click. That is not a flicker. |
| `showed for 50 ms while the pointer moved, 528x32 at 64,320` | Probably something that lit up as the pointer passed. kine [can't tell](/docs/flickers#when-kine-cant-tell) it from a flicker. |
| `moved for 2.10s, which can hide a flicker, 1280x720 at 0,0` | So much moved here that a flicker could have gone unseen |
| `the microphone was off for 4.70s` | It was [switched off](/docs/embedding#switch-the-microphone) from here on, and its track is silent |
| `the command started`, `the command was done` | The command that `kine check` ran |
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

With both, both must be true. It prints one line for everything that was not, and for every stretch in which it can't tell.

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
| 4 | kine can't tell, and says why. Neither a pass nor a fail. |
