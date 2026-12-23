---
title: How it works
description: Why a quiet screen costs almost nothing, and how a flicker is told from movement.
order: 12
category: Reference
---

## Recording

Most recorders take a picture of the whole screen at a fixed rate and compress each one. kine does it the other way around:

1. It sleeps until the system reports that something was drawn, and where.
2. It reads only that part of the screen.
3. It compares it with the last picture in tiles of 16 by 16 pixels. Apps often draw the same thing again, and that is not a change.
4. If a tile is really different, it stores a frame with the time of the change.

The frame rate of the video therefore varies, and every frame has its real time.

- **On Linux** the reports come from the X11 DAMAGE extension, the pictures through shared memory, and openh264 encodes them in software.
- **On a Mac** ScreenCaptureKit delivers both, and the hardware encoder compresses them.
- **From a browser** the pictures come through its debugging connection, one each time the page was drawn anew. When the page is quiet, kine also asks for its layout and its accessibility tree, and joins the two to name places. For clicks it adds a small listener to the page, in a world of its own that the page's scripts can't see.

## Finding flickers

Every tile remembers what it showed before and when. A tile that returns to an earlier state within 150 ms is suspicious. That alone isn't enough: when a page scrolls, tiles return to white all the time.

So kine looks at the group of tiles that returned together, at what happened around them just before and after, and at how strong the change was compared with its surroundings. Something that moved leaves traces next to it. A flicker doesn't.

[Measurements](/docs/measurements) shows how well this works, and [Flickers and slow changes](/docs/flickers#what-it-can-miss) what it can miss. The rules are in [analyze.rs](https://github.com/amxv/kinescope/blob/main/src/analyze.rs).

## The name

Before videotape, live television was saved by pointing a film camera at a monitor. The machine and the film it made were both called a kinescope, or kine.
