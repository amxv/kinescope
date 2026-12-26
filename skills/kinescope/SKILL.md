---
name: kinescope
description: Record a web page or a screen and find out what changed, when and where, with the kine command. Use it to check animations, flickers, jumps or slow transitions in an app or page you work on, also in a hidden browser driven by agent-browser or Playwright, to show that a change works, or to look into a clip folder that contains timeline.json.
license: Apache-2.0
compatibility: Needs the kine command on macOS 15 or later with Apple silicon, or on Linux. Recording a page needs a Chromium browser, recording a screen on Linux an X11 display such as Xvfb.
---

# kinescope

`kine` records a page or a display into a clip: a folder with `video.mp4`, PNG stills and `timeline.json`. Work with the timeline first and with pictures second. You rarely need the video.

## Respect the person

- A clip holds everything on the display. On someone's own computer, record it only when they asked for it, and as briefly as the task allows. Prefer a page in a hidden browser, or a virtual display.
- Add `--microphone` or `--system-audio` only if the user asked for sound. Where `kine show` says `the microphone was off`, the person switched it off on purpose: silence there is no fault.
- Look at pictures only as far as the task needs, and delete clips that nobody needs any more. kine never does.

## Check a web page

The browser can be hidden, no screen permission is needed, and kine names the elements. With agent-browser, this one command records, clicks, waits until the page is quiet and gives the verdict:

```bash
kine check clip --browser "$(agent-browser get cdp-url)" -- agent-browser click @e3
```

It prints what changed and when, then what is wrong. Status 0 means no flicker, 3 a flicker, 4 that kine can't tell, 1 that the command failed. Add `--repeat 5` for what happens only sometimes, and `--settles-within 0.4` for slow transitions. The command can be anything, also `sh -c '…'` for several steps.

Use the same `--session` in every agent-browser command. `--browser` also takes a port or a `ws://` address. If several pages are visible, add `--page` with a part of the address.

## Record what you trigger

`kine check -- COMMAND` does the same for a display. If you need more than one command can do, never guess a delay. Start kine, wait for `ready`, then act:

```bash
kine record clip --events --until-still 1 --seconds 20 | while read -r event; do
  case "$event" in *'"ready"'*) ./trigger & ;; esac
done
```

`--until-still 1` stops once nothing has changed for a second. Something that always moves, such as a spinner, never gets there, so also give `--seconds`.

On a machine without a display, start one: `xvfb-run -s "-screen 0 1280x800x24" ./your-script`.

## Find out what happened

```bash
kine show clip                       # one timeline of changes, flickers and stills
kine page clip                       # a recorded page as text: roles, names, places (--at SECONDS)
kine assert clip --no-flicker        # exit status 0 if true, 3 if false, 4 if it can't tell
kine assert clip --settles-within 0.4
kine sheet clip overview.png         # all stills on one picture
kine frame clip --at 4.08 a.png      # one moment, full size
```

- Status 4 means that kine can't tell, and the output says when and why. Status 1 is an error. Never report either as a passed or failed test. If movement could have hidden a flicker, stop that movement, for example with `prefers-reduced-motion`, and check again.
- For a flicker, take frames just before, during and after it. Its place is given in pixels, and on a page also as an element such as `menu "Options" (ul.menu)`. That says where it flickered, not which code did it.
- A single tile of 16 by 16 pixels that flickers while something slides is often only the edge of it. Look at frames before you go after it.
- What flickers in one place at even intervals is usually meant to blink, such as a caret.
- `started_at` in `timeline.json` is Unix time. Add a moment's seconds to find it in logs.
- The pointer is not in the picture.

Say what you saw and how you know: the times, the measurement or the picture. A clip without a flicker shows only that nothing flickered while you recorded.

## When it fails

| Message | What to do |
|---|---|
| may not record the screen | On a Mac the app you run in needs System Settings, Privacy & Security, Screen & System Audio Recording. Ask the user, and do not retry until they did it. |
| cannot open the X display | Set `DISPLAY`, or start a virtual display. |
| no browser answers | The browser is closed or the address is old. Ask for it again. |
| page is in the background | Browsers don't draw it there. Switch to its tab, or use a headless browser. |
| belongs to an app | This kine is part of an app and records only for it. Use one installed on its own. |
| belongs to … and is updated with it | Nothing to do: the app brings its own kine. |
| changed its size | Record again without resizing. |
