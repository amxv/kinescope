---
title: Flickers and slow changes
description: What kine calls a flicker, how to test for it, and what it can miss.
order: 5
category: Guides
---

## What counts as a flicker

A part of the screen that changes and is back within 150 milliseconds, exactly as it was. It can be one frame long. Typical causes are a view that renders twice, a style that loads late, or a list that is emptied before it is filled again.

Many things change quickly and are no bug. kine leaves these out:

- **Things that move.** What slides, jumps or scrolls can look the same for a moment, but its surroundings show that it moved.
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

## Slow changes

An activity is a stretch in which the screen kept changing, up to the moment it was quiet for 0.3 seconds. Test how long it took:

```sh
kine assert clip --settles-within 0.4
```

This is true if no activity took longer than 0.4 seconds. You can use both tests in one command.

## What it can miss

- **A flicker under another animation in the same place.** If something fades over the spot at the same time, the picture never returns to exactly what it was. Test with that animation turned off.
- **A flash of a single frame at the display's full rate, now and then.** On a Mac in normal use, kine found 57 of 60 flashes that lasted one frame at 60 Hz.
- **Anything longer than 150 milliseconds.** It appears in the timeline as an ordinary change.

And it can report something that isn't a bug: a small thing that jumps a little further than its own width on every frame. What flashes at the same place in even intervals is usually meant to.

A flicker often shows up only sometimes. Record the same action a few times before you trust that it is gone.
