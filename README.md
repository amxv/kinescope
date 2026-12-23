# kinescope

Record a screen so that a coding agent can check its own work: what changed, when, where, and whether anything flickered.

```sh
kine record clip --seconds 10      # video, stills and a timeline
kine show clip                     # what happened
kine assert clip --no-flicker      # exit status 0 if true, 3 if false
```

Agents see code and still pictures. They miss what happens between two screenshots: a menu that flashes, a list that jumps, a spinner that never stops. kinescope records a display and writes down every change, so an agent can look at the right moment, or test for the problem without looking at all.

- **A quiet screen costs almost nothing.** It waits until the system reports a change instead of grabbing the whole screen many times a second.
- **It finds single-frame flickers**, also beside streaming text or an animation.
- **Clips are plain folders** with an MP4, PNG stills and [JSON](docs/clip-format.md) that any tool can read.
- **It is one small program.** It needs no ffmpeg, no browser and no account, and never sends your recordings anywhere.

The name comes from the first screen recordings. Before videotape, live television was saved by pointing a film camera at a monitor, and the result was called a kinescope, or kine.

> [!NOTE]
> This is an early version. The clip format and the commands may still change before 1.0.

## Install

```sh
curl -fsSL https://github.com/amxv/kinescope/releases/latest/download/install.sh | sh
```

This checks the download and puts `kine` in `~/.local/bin`. Add `| sh -s -- --dir /some/folder` to choose another place.

| System | Needs |
|---|---|
| Mac with Apple silicon | macOS 15 or later. Allow the app you run `kine` in under System Settings, Privacy & Security, Screen & System Audio Recording. |
| Linux, x86-64 | An X11 display with the DAMAGE extension, such as Xvfb, and glibc 2.39 or later |

To stay up to date:

```sh
kine upgrade             # install the latest version, or only look with --check
kine auto-update on      # do that once a day. Off unless you turn it on
```

You can also unpack an archive from the [releases](https://github.com/amxv/kinescope/releases) yourself. The Mac program is not notarized, so macOS blocks a copy that a browser downloaded until you run `xattr -d com.apple.quarantine kine`.

## Use

```sh
kine displays                                  # what can be recorded
kine record clip --until-still 2               # stop once nothing has changed for 2 seconds
kine record clip --system-audio --microphone   # with sound, on a Mac
kine record clip --events                      # print `ready` and `complete`, stop with Ctrl-C
kine frame clip --at 4.08 flash.png            # one moment as a picture
kine sheet clip overview.png                   # all stills on one picture
kine assert clip --settles-within 0.4          # no change took longer than 0.4 seconds
```

`kine show` prints one timeline:

```text
14.0s, 1280x800, 432 frames, 327 KB
   0.005  changed for 13.98s, 431 frames, 1232x656 at 32,32
   4.076  FLICKER for 21 ms, 208x80 at 1056,304
   5.092  FLICKER for 21 ms, 208x80 at 1056,304
```

To record something you trigger, wait for `ready` first. Everything that happens after it is in the clip:

```sh
kine record clip --events --until-still 1 | while read -r event; do
  case "$event" in *'"ready"'*) ./open-the-menu & ;; esac
done
kine assert clip --no-flicker
```

`kine COMMAND --help` lists every option.

### For agents

Every archive contains a `SKILL.md` that teaches an agent the commands. Copy it to where your agent looks for skills, for example `~/.agents/skills/kinescope/`.

### In your own app

[steno](https://github.com/amxv/steno), a dictation app for the Mac, contains kine to let people show things to their agents. An app starts `kine record` with `--events` and `--stop-with-parent`, reads the events and gets a clip. macOS lends an app's screen recording permission to every program in its bundle, so a kine inside an app records only when that app itself started it.

## How it works

kine sleeps until the system reports a change, reads only the changed area, compares it in tiles of 16 by 16 pixels and saves a frame only if something really changed. Frame times are the real ones.

- **On Linux** it uses X11 damage reports, shared memory and openh264.
- **On a Mac** it uses ScreenCaptureKit, which names the changed areas, and the hardware encoder. System audio and the microphone are separate tracks. The pointer is left out of the picture, because it would count as a change everywhere it goes.

A flicker is a group of tiles that change and return to exactly what they were within 150 ms. Things that slide, jump or scroll look the same for a moment and are ruled out. Constant small animations, such as drifting dots, are counted and not listed, unless something stands out from them.

## Measurements

Most screen recorders grab the whole screen many times a second, whether or not anything happened. An app that an agent checks is quiet most of the time, and there kine has next to nothing to do.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/frames-dark.svg">
  <img src="docs/images/frames-light.svg" alt="Frames stored in 10 seconds: kine stores 1 of an idle screen and 21 of a blinking caret, ffmpeg stores 600 of either." width="800">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/cpu-dark.svg">
  <img src="docs/images/cpu-light.svg" alt="Processor time in percent of one core, kine against ffmpeg: idle 0.3 against 63.3, blinking caret 1.6 against 63.6, small moving square 19.0 against 63.6, every pixel changing 115.5 against 78.1." width="800">
</picture>

When every pixel changes all the time, as in a full-screen video, ffmpeg is the better choice.

<details>
<summary>All numbers, and how they were measured</summary>

A virtual display of 1280 by 800 on Linux, on an Intel Skylake-U laptop without a usable GPU, 10 seconds each. CPU is in percent of one core. The charts show ffmpeg at 60 fps, the most that kine records there. Both use a fast preset, but not the same quality, so file sizes would not be a fair comparison.

| Screen | | kine | ffmpeg 60 fps, ultrafast | ffmpeg 30 fps, ultrafast |
|---|---|---|---|---|
| Idle | CPU | 0.3 | 63.3 | 31.7 |
| | Frames | 1 | 600 | 300 |
| Blinking caret | CPU | 1.6 | 63.6 | 31.9 |
| | Frames | 21 | 600 | 300 |
| Small moving square, 60 fps | CPU | 19.0 | 63.6 | 32.0 |
| | Frames | 588 | 600 | 300 |
| Every pixel changing, 60 fps | CPU | 115.5 | 78.1 | 40.4 |
| | Frames | 570 | 600 | 300 |

Peak memory was 32 to 71 MB, against 71 to 72 MB. Repeat it with `bench/compare.py`.

</details>

### Flickers

Flashes at known times that kine found, and what it reported wrongly:

| Scene | Found | False |
|---|---|---|
| Linux: still screen, 4 to 100 ms | 240 of 240 | 0 |
| Linux: touching streaming text, 17 to 100 ms | 159 of 160 | 0 |
| Linux: over 90 drifting dots, 17 to 100 ms | 160 of 160 | 5 |
| Linux: scrolling at four speeds, no flashes | | 0 |
| Mac in normal use, two displays, 33 to 100 ms | 180 of 180 | not known |
| Mac in normal use, two displays, 17 ms | 57 of 60 | not known |

On a Mac in use nobody knows how much really flickered, so what kine reported beside the test flashes was not scored.

On a Mac with Apple silicon, recording took 8 to 12 percent of one core on a mostly quiet 2880 by 1800 display, about 40 percent on a 1920 by 1080 display with a constant animation, and 50 MB of memory.

## Limits

- Full-screen motion on Linux costs more than ffmpeg, because it is encoded without a GPU.
- Wayland and Windows are not supported yet. There are no recordings of single windows and no zooms, and the pointer is not drawn. Audio is recorded only on a Mac.
- Clicks are noted only on a Mac, and only if the app that runs kine may already listen to input. kine never asks for it.
- A recording that is killed keeps its video on a Mac, except the last seconds, but has no timeline. On Linux it cannot be read.
- `kine frame` reads clips on the system that recorded them. Stills and JSON can be read anywhere.
- A small thing that jumps a little further than its own width on every frame can be reported as flicker.

## Privacy

A clip holds everything on the display while you record, also messages and notifications, and with audio also what others say. It stays on your computer until you share it. kine uses the network only for `kine upgrade` and for automatic updates, if you turn them on, and then only to download from GitHub. It asks macOS only for screen recording and, with `--microphone`, for the microphone.

## Contributing

[CONTRIBUTING.md](CONTRIBUTING.md) says how to propose a change, and [AGENTS.md](AGENTS.md) how to build, test and measure. The [changelog](CHANGELOG.md) lists what is new.

## License

[Apache-2.0](LICENSE). The notices of the code that kine links are in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).

The Linux program contains openh264, built from source. H.264 is covered by patents in some countries, and Cisco's patent license covers only the binaries that Cisco distributes itself.
