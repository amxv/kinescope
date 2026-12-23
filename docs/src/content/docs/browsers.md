---
title: Record a page
description: Record a page in a hidden browser, and learn which element changed or flickered.
order: 4
category: Guides
---

If what you check is a web page, record the page instead of a screen. kine then connects to the browser through its debugging connection, the same one that agent-browser, Playwright and Puppeteer use.

- **The browser can be hidden.** No window, no virtual display, and on a Mac no permission to record the screen.
- **Only the page is recorded**, not the person's other windows and notifications.
- **kine knows the page.** It says which element changed, flickered or was clicked, not only where.

It works with Chromium browsers: Chrome, Edge, Brave and the ones that automation tools bring along.

## With agent-browser

Open the page, start kine on the same browser, and do the action when kine is ready:

```sh
agent-browser open http://localhost:3000

kine record clip --browser "$(agent-browser get cdp-url)" --events --until-still 1 --seconds 20 |
while read -r event; do
  case "$event" in *'"ready"'*) agent-browser click "#options" & ;; esac
done

kine show clip
```

```text
1.7s, 1280x634, 5 frames, 6 KB
   0.393  changed for 0.30s, 4 frames, menu "Options" (ul.menu), 256x128 at 32,96
   0.397  clicked button "Options" (button#options)
   0.676  FLICKER for 17 ms, menu "Options" (ul.menu), 256x96 at 32,128
   0.693  settled, stills/000.693.png
```

The click opened the menu, and 280 milliseconds later the menu was gone for one frame. If you use a named session, add `--session NAME` to every `agent-browser` command, also the one inside `$( )`.

## With other browsers

`--browser` takes a port, an `http://` address or a `ws://` address:

```sh
chrome --headless=new --remote-debugging-port=9222 http://localhost:3000 &
kine record clip --browser 9222 --seconds 5
```

If several pages are visible, kine lists them. Choose one by a part of its address or title: `--page settings`.

Anyone who can reach a debugging port controls that browser. Keep it on your own computer, and use a separate browser profile.

## The page as text

kine keeps a list of what is on the page, once at the beginning and again each time it settled. Often that answers a question without a picture:

```sh
kine page clip             # at the end
kine page clip --at 0      # at the beginning
```

```text
0.693s  http://127.0.0.1:8931/  Notes
heading "Notes"  1200x38 at 40,40
button "Options" (button#options)  78x35 at 40,99
menu "Options" (ul.menu)  236x70 at 40,142
menuitem "Rename"  220x18 at 48,150
menuitem "Duplicate"  220x18 at 48,168
menuitem "Delete"  220x18 at 48,186
```

Each line has the role and name that assistive technology gets, then the tag with its test ID, ID or first classes, then the place.

## How to read the names

- `menu "Options" (ul.menu)`: the change covers about this element.
- `inside main (main#app)`: it is a smaller part of this element.
- The name comes from the page at the moments when it was quiet. Something that only ever appeared for a moment gets the name of what is around it.
- Names say where something changed, not which code did it.

## What it can miss

- **Changes while the whole page moves.** The browser then sends about 20 pictures a second instead of 60, and kine reports no flickers in front of such a background. Next to a spinner or over a scrolling page it does.
- **The inside of frames from other places.** They are in the picture, but have no names.
- **What is drawn on a canvas** has a place, but no name.
- **Other tabs.** kine records one. It stays with it when it goes to another address, and stops when it is closed, changes its size or goes to the background.
- **Sound.** Record the screen for that.

A hidden browser also draws a little differently from one with a window. For what happens only on a real screen, [record the screen](/docs/agents).
