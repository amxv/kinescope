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
- **It is one small program.** It needs no ffmpeg, no browser and no account, and sends nothing anywhere.

The name comes from the first screen recordings. Before videotape, live television was saved by pointing a film camera at a monitor, and the result was called a kinescope, or kine.

> [!NOTE]
> This is an early version. The clip format and the commands may still change before 1.0.

## Install

Download the archive for your system from the [releases](https://github.com/amxv/kinescope/releases), unpack it and put `kine` on your PATH.

| System | Needs |
|---|---|
| Mac with Apple silicon | macOS 15 or later. Allow the app you run `kine` in under System Settings, Privacy & Security, Screen & System Audio Recording. |
| Linux, x86-64 | An X11 display with the DAMAGE extension, such as Xvfb, and glibc 2.39 or later |

The Mac program is not notarized. If macOS refuses to open it, run `xattr -d com.apple.quarantine kine`.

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

CPU in percent of one core, for a virtual display of 1280 by 800 on an Intel Skylake-U laptop without a usable GPU, 10 seconds each:

| Screen | kine | ffmpeg 60 fps, ultrafast | ffmpeg 30 fps, ultrafast |
|---|---|---|---|
| Idle | 0.3 | 63.8 | 31.7 |
| Blinking caret | 1.5 | 63.9 | 31.8 |
| Small moving square, 60 fps | 20.2 | 63.9 | 32.3 |
| Every pixel changing, 60 fps | 107.6 | 78.7 | 40.7 |

Peak memory was 32 to 64 MB, against 71 to 77 MB. The encoders do not use the same quality setting, so file sizes would not be a fair comparison.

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

A clip holds everything on the display while you record, also messages and notifications, and with audio also what others say. It stays on your computer until you share it. kine opens no network connection, and asks macOS only for screen recording and, with `--microphone`, for the microphone.

## Contributing

[CONTRIBUTING.md](CONTRIBUTING.md) says how to propose a change, and [AGENTS.md](AGENTS.md) how to build, test and measure. The [changelog](CHANGELOG.md) lists what is new.

## License

[Apache-2.0](LICENSE). The notices of the code that kine links are in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).

The Linux program contains openh264, built from source. H.264 is covered by patents in some countries, and Cisco's patent license covers only the binaries that Cisco distributes itself.
