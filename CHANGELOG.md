# Changelog

## 0.5.0 (2026-12-26)

- **Switch the microphone off and on while recording.** With `kine record --control`, an app that starts kine writes `microphone off SECONDS` and `microphone on SECONDS` to its stdin, with the moment of the click on the Mac's host clock. While it is off the track is silent, cut at exactly that moment, and nothing said then gets into a file, however the recording ends. Sound and picture stay together.
- The timeline lists when it was off as `microphone_off`, and `kine show` says so.
- With `--control`, sound of the microphone that a busy Mac skips becomes silence. Before, all that followed came too early.

## 0.4.0 (2026-12-25)

- **Rows and buttons that light up as the pointer passes are no longer reported as flickers.** They are listed on their own, as `hovers` in the timeline. Because a flicker could look the same, `kine assert --no-flicker` ends with status 4 for them.
- **Scrolling quickly through text no longer looks like flickers.** kine now recognizes what scrolled up or down, where it reported the gaps between lines that rushed past.
- **Typing no longer looks like flickers.** The caret that moves on with each letter is counted as an animation.
- Differences of up to 4 of the 255 levels of a colour are ignored everywhere. The soft glow around some windows was reported as dozens of flickers that nobody could see.

## 0.3.2 (2026-12-24)

- A pressed button is no longer reported as a flicker in a browser that is slow to draw either, as at the first click after it opened.

## 0.3.1 (2026-12-24)

- On a page, a button that looks pressed while it is clicked is no longer reported as a flicker. `kine show` says `looked pressed for 60 ms`, and the timeline lists it in `presses`. If the page itself changes the button for a moment, that is still a flicker.

## 0.3.0 (2026-12-24)

- **Check an action with one command.** `kine check --browser ADDRESS -- agent-browser click "#options"` waits until it records, runs the command, waits until the page is quiet and says whether anything flickered. `--repeat 5` does it five times, for what happens only sometimes.
- **kine says when it can't tell.** Where a large part of the screen moves for half a second or longer, a flicker can go unseen. The timeline lists such stretches as `unclear`, and `kine assert --no-flicker` ends with status 4 instead of 0. A recording that ended early does the same, and says why in `ended_early`.
- **`--until-still` no longer waits for a blinking caret.** Something small that only looks as it did before doesn't count as a change there.
- Fewer false alarms while a sidebar or panel slides: gaps between words that slide past are counted as animation, and differences in colour too small to see are ignored.
- A click on a page that was recorded before is listed once, not once for every recording.

## 0.2.1 (2026-12-23)

- Recording a page on a Mac no longer fails now and then with "the video could not be finished", which lost the clip.
- A picture that the browser delivers late is skipped. Before, it could look like a flicker of one frame that never happened.

## 0.2.0 (2026-12-23)

- **Record a web page in a hidden browser.** `kine record --browser` takes the debugging address of a Chromium browser, such as the one from `agent-browser get cdp-url`. It needs no display and no permission, and only the page is in the clip.
- On a recorded page, kine names what changed, flickered or was clicked: `FLICKER for 17 ms, menu "Options" (ul.menu)`. The timeline has it as `on`, and lists the addresses the page went to as `visits`.
- `kine page` prints what was on a recorded page as text.
- A flash is found although something small, such as a spinner, moves elsewhere. Before, a strong spinner could hide it.
- A spinner that starts or stops is no longer reported as a flicker.

## 0.1.2 (2026-12-23)

- Record whichever display you are working on: with `--follow` on a Mac, the video goes along when the pointer moves to another display. `displays` in the timeline says which one it shows from when on.
- Recordings on a Mac start in about half the time.
- An error while recording on a Mac ends the clip there instead of losing it.

## 0.1.1 (2026-12-23)

The first public version. It records and reads clips exactly as 0.1.0 does.

- Install with one command, see the README.
- Install the latest version over the current one with `kine upgrade`, or only look for it with `--check`.
- Turn on daily updates with `kine auto-update on`. They are off unless you do. A kine that belongs to an app is updated with that app.

## 0.1.0 (2026-12-23)

The first version.

- Record a display with `kine record`: on a Mac with Apple silicon, or X11 on Linux, including virtual displays.
- Record system audio and the microphone on separate tracks, on a Mac.
- See what changed, what flickered and when the screen settled with `kine show`.
- Look at one moment with `kine frame`, or at all stills on one picture with `kine sheet`.
- Test a clip with `kine assert`: `--no-flicker` and `--settles-within`.
- Drive a recording from a program with `--events`, `--until-still`, `--exclude` and `--stop-with-parent`.
