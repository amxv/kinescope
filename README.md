# kinescope

A screen recorder for coding agents. It tells them what changed on the screen, when, where, and what flickered.

Agents check their work with screenshots, and bugs happen between them: a menu that flashes, a list that jumps, a page that takes a second to settle. `kine` records a web page or a display and writes down every change, so an agent can test for that or go straight to the right moment.

**[kinescope.ashray.xyz](https://kinescope.ashray.xyz)** shows it at work, with measurements and all the docs.

## Install

```sh
curl -fsSL https://kinescope.ashray.xyz/install.sh | sh
```

For Macs with Apple silicon (macOS 15 or later) and Linux with X11 on x86-64. `kine upgrade` installs a newer version.

## Use

```sh
kine record clip --until-still 1     # stops once the screen has settled
kine show clip                       # what happened, on one timeline
kine assert clip --no-flicker        # exit status 0 if true, 3 if false, 4 if it can't tell
```

```text
2.4s, 1280x800, 4 frames, 43 KB
   0.555  changed for 0.32s, 3 frames, 944x720 at 160,0
   0.833  FLICKER for 40 ms, 288x320 at 768,64
   0.873  settled, stills/000.873.png
```

For a web page, connect it to the browser your agent already drives. The browser can stay hidden, and kine names what changed:

```sh
kine record clip --browser "$(agent-browser get cdp-url)" --until-still 1
```

```text
   0.397  clicked button "Options" (button#options)
   0.676  FLICKER for 17 ms, menu "Options" (ul.menu), 256x96 at 32,128
```

A clip is a plain folder with an MP4, PNG stills and JSON. It stays on your computer.

A quiet screen costs almost nothing, because kine sleeps until something changes: [0.3% of a core where ffmpeg takes 63%](https://kinescope.ashray.xyz/docs/measurements).

## Docs

- [Quickstart](https://kinescope.ashray.xyz/docs/quickstart)
- [For coding agents](https://kinescope.ashray.xyz/docs/agents), with a skill to install
- [Record a page](https://kinescope.ashray.xyz/docs/browsers) in a hidden browser
- [Flickers and slow changes](https://kinescope.ashray.xyz/docs/flickers), and what kine can miss
- [Continuous integration](https://kinescope.ashray.xyz/docs/continuous-integration)
- [Commands](https://kinescope.ashray.xyz/docs/commands) and [clip format](https://kinescope.ashray.xyz/docs/clip-format)

This is an early version. Commands and the clip format may still change before 1.0. Windows and Wayland are not supported yet.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md), and [AGENTS.md](AGENTS.md) for how to build and test.

## License

[Apache-2.0](LICENSE), with the notices of linked code in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt). The Linux program contains openh264, built from source. H.264 is covered by patents in some countries, and Cisco's patent license covers only the binaries that Cisco distributes itself.
