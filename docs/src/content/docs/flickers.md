---
title: Flickers and slow changes
description: What kine calls a flicker, how to test for it, and what it can miss.
order: 5
category: Guides
---

## What counts as a flicker

A part of the screen that changes and is back within 150 milliseconds, exactly as it was. It can be one frame long. Typical causes are a view that renders twice, a style that loads late, or a list that is emptied before it is filled again.

Many things change quickly and are no bug. kine leaves these out:

- **Things that move.** What slides, jumps or scrolls can look the same for a moment, but its surroundings show that it moved. kine recognizes scrolling up and down by the picture itself. If a page jumps for a moment and jumps back, that is a flicker.
- **The pressed look of what is clicked**, on a recorded page. If the page itself changes a button and changes it back, it still counts.
- **What nobody can see.** Browsers round some colours differently from one frame to the next, and the soft glow around a window never stands quite still. kine ignores differences of up to 4 of the 255 levels of a colour.
- **The caret while someone types.** It is counted like the animations below. Where it jumps to the next line, it can still be reported.
- **Small gaps between words that slide past**, as when a sidebar opens. They are counted like the animations below.
- **Constant small animations**, such as drifting dots. They are counted, and `kine show` says how many there were. Something larger, stronger or in another part of the screen is still reported.

A caret that blinks twice a second is not a flicker, because it stays longer than 150 milliseconds.

## Test for it

```sh
kine assert clip --no-flicker
```

```text
flicker at 0.833s for 40 ms
```

To see it, take frames just before, during and after it:

```sh
kine frame clip --at 0.80 before.png
kine frame clip --at 0.84 during.png
kine frame clip --at 0.90 after.png
```

## When kine can't tell

If a tenth of the screen or more keeps moving for half a second or longer, a flicker there looks like a part of the movement. Then kine neither says that all is well nor that something is wrong:

```text
can't tell from 0.350s to 3.050s: movement can hide a flicker, div#background
```

The exit status is 4. Turn that movement off and record again, or look at frames from that time. A flicker that kine did find still counts, with status 3.

The same goes for something that shows for a moment while the pointer moves. Rows and buttons light up as the pointer passes over them, and that looks like a flicker:

```text
can't tell at 1.250s: something showed for 50 ms while the pointer moved, menuitem "Copy"
```

Leave the pointer still and record again. What shows after a click, or while the pointer rests, counts as a flicker as before.

## Slow changes

An activity is a stretch in which the screen kept changing, up to the moment it was quiet for 0.3 seconds. Test how long it took:

```sh
kine assert clip --settles-within 0.4
```

This is true if no activity took longer than 0.4 seconds. You can use both tests in one command.

## What it can miss

- **A flicker under another animation in the same place.** If something fades over the spot at the same time, the picture never returns to exactly what it was. If it covers much of the screen for half a second or longer, kine [says that it can't tell](#when-kine-cant-tell). It says nothing about shorter or smaller ones, because nearly every page has some. Test with that animation turned off.
- **A flash of a single frame at the display's full rate, now and then.** On a Mac in normal use, kine found 57 of 60 flashes that lasted one frame at 60 Hz.
- **Anything longer than 150 milliseconds.** It appears in the timeline as an ordinary change.

And it can report something that isn't a bug: a small thing that jumps a little further than its own width on every frame, or the edge of something that slides, above all where only about 20 frames a second are drawn. Such places are often a single tile of 16 by 16 pixels. What flashes at the same place in even intervals is usually meant to.

A flicker often shows up only sometimes. Record the same action a few times before you trust that it is gone, for example with [`kine check --repeat 5`](/docs/commands#kine-check).
