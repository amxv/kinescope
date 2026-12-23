---
title: For coding agents
description: How an agent records its own work, waits for the right moment and gets a clear answer.
order: 3
category: Guides
---

An agent that changes an interface usually checks it with a screenshot before and one after. Both can look right while the screen flashed, jumped or took a second to settle in between. With kine it can check what happened in between, mostly without looking at a picture.

## Teach your agent

kinescope comes with a skill, a short file that tells an agent when and how to use the command. Put it where your agent looks for skills, for example:

```sh
mkdir -p ~/.agents/skills/kinescope
curl -fsSL https://kinescope.ashray.xyz/SKILL.md -o ~/.agents/skills/kinescope/SKILL.md
```

Then ask for it in plain words:

> Open the options menu and check with kine that it doesn't flicker.

An agent without skills can read this page. Every page here is also available as Markdown: add `.md` to its address, or start at [llms.txt](/llms.txt).

## Record what you trigger

Don't start a recording and hope that a delay is long enough. With `--events`, kine prints a line when the first frame is in. Everything after that line is in the clip.

```sh
kine record clip --events --until-still 1 --seconds 20 | while read -r event; do
  case "$event" in *'"ready"'*) ./open-the-menu & ;; esac
done
```

- **`--until-still 1`** ends the recording once nothing has changed for a second, so nobody has to guess how long it takes.
- **`--seconds 20`** is the limit. A spinner or a video never becomes still.
- **`./open-the-menu`** stands for whatever makes it happen: a click through your browser automation, a key press, a request.

For a page or a display, `kine check` does all of this in one command, and tests it too:

```sh
kine check --browser "$(agent-browser get cdp-url)" -- agent-browser click "#options"
```

After `kine record`, ask:

```sh
kine show clip
kine assert clip --no-flicker
```

## What the exit status says

| Status | Meaning |
|---|---|
| 0 | True. There was no flicker, or everything settled in time. |
| 3 | False. kine prints when it happened and for how long. |
| 4 | kine can't tell, for example because everything moved. It prints when and why. This is never a pass or a fail. |
| 1 | Something went wrong, for example the clip is missing. This is no answer either. |
| 2 | The command was not written correctly. |

## Record a web page

If your agent drives a browser, let kine record that page directly. The browser stays hidden, and kine names the element that changed or flickered:

```sh
kine check --browser "$(agent-browser get cdp-url)" -- agent-browser click "#options"
```

[Record a page](/docs/browsers) shows the whole way.

## Record an app without a screen

On a server, run the app and kine on the same virtual display:

```sh
xvfb-run -a -s "-screen 0 1280x800x24" ./check-the-menu
```

Keep in mind that kine records the whole display. A second window, a notification or a blinking caret in another place is recorded too. The place that each line names tells you which is which.

## Say how you know

A clip shows what happened while it was recorded, and nothing more. "I opened the menu three times and kine found no flicker" is a result, and `--repeat 3` gives it to you. "The flicker is fixed" is a conclusion, and one recording rarely proves it.

## On someone's own computer

A clip holds everything on the display, also messages that have nothing to do with the task. The skill tells agents to record only when asked, for as short a time as the task needs, without sound unless the user wants it, and to delete clips that are no longer needed.
