---
title: Troubleshooting
description: What the messages of kine mean and what to do about them.
order: 14
category: Reference
---

## Recording doesn't start

| Message | What to do |
|---|---|
| `the app that runs kine may not record the screen` | On a Mac, allow that app in **System Settings → Privacy & Security → Screen & System Audio Recording** and reopen it. |
| `cannot open the X display` | On Linux, `DISPLAY` is not set or nothing runs there. Start a virtual display with `xvfb-run`. |
| `the display has no DAMAGE extension` | Use another X server. Xvfb and Xorg have it. |
| `this display's pixel format is not supported` | Use a depth of 24 bits, as in `-screen 0 1280x800x24`. |
| `cannot create clip: File exists` | A clip never overwrites a folder. Choose another name or delete the old one. |
| `this kine belongs to …, and only that app can record with it` | You started the kine inside an app. [Install](/docs/install) one of your own. |
| `no browser answers at …` | Start the browser with `--remote-debugging-port`, or check the port. With agent-browser, use the address from `agent-browser get cdp-url`. |
| `choose one of these pages with --page` | Several pages are visible. Name one by a part of its address or title. |
| `this page is in the background` | Browsers don't draw tabs that nobody sees, so there is nothing to record. Bring it to the front, or give it a hidden browser of its own. |
| `recording audio works only on a Mac so far` | Leave out `--system-audio` and `--microphone` on Linux. |

## The recording never ends

`--until-still` waits until nothing changes anywhere on the display. A caret, a clock or a spinner keeps it going. Always add `--seconds` as a limit.

## The clip has no timeline

kine writes `timeline.json` last. If it was killed, the timeline is missing. On a Mac the video up to the last few seconds can still be played, on Linux it can't. End a recording with Ctrl-C or SIGTERM, and kine finishes it.

If the display changes its resolution during a recording, or a page its size, kine ends the clip there and says so.

## It found no flicker, but I saw one

Record it again with the default frame rate. Then see [what it can miss](/docs/flickers#what-it-can-miss).

## Something else

[Open an issue](https://github.com/amxv/kinescope/issues) with your system, `kine --version`, the command and its output. For a flicker that was missed or reported wrongly, the `timeline.json` helps most. Share pictures or video only if nothing private is on them.
