---
title: Clip format
description: The files in a clip and every field of its timeline.
order: 10
category: Reference
---

A clip is a folder. `kine record` creates it, and any program may read it.

| File | Holds |
|---|---|
| `video.mp4` | H.264 with the real time of every frame, so the frame rate varies. Audio tracks follow in the order of `audio`. |
| `timeline.json` | What happened, described below. Written last: a folder without it is unfinished. |
| `stills/` | PNG pictures of the screen each time it settled, named after the second. At most 200. |
| `page.json` | Only for a recorded page: what was on it, described below. |
| `notes.json` | Optional, from the app that started kine. |

Times are seconds from the start of the video. Places are pixels of the video, from the top left. Fields may be added, and readers should ignore those they do not know. `version` changes when a field is removed or changes its meaning.

## timeline.json

| Field | Meaning |
|---|---|
| `version` | 1 |
| `started_at` | Unix time of second 0. Add a time from the clip to find it in a log. |
| `seconds` | Length |
| `width`, `height` | Size of the video |
| `scale` | Pixels per point of the first display: 2 on a Retina display |
| `displays` | On a Mac, the displays that the video shows, one entry for each change: `at`, `id`, `scale` and the `area` it fills. `scale` is pixels of the video per point of that display. |
| `frames` | Frames in the video, one for each change |
| `merged_frames` | Changes that share a frame with the next one because encoding fell behind |
| `video_bytes` | Size of the video |
| `audio` | The audio tracks in order: `system`, `microphone` |
| `microphone_off` | When the microphone was [switched off](/docs/embedding#switch-the-microphone): `start` and `end` of each time. Its track is silent there. Left out if it never was. |
| `cpu_seconds` | Processor time of the recorder |
| `activities` | Stretches in which the screen kept changing, separated by 0.3 quiet seconds: `start`, `end`, `frames` and `area` |
| `flickers` | What changed and returned to what it was within 150 ms: `at`, `seconds` and `area` |
| `presses` | On a page: what looked pressed for a moment while it was clicked, with the same fields as a flicker. Left out if there was nothing. |
| `hovers` | What showed for a moment while the pointer moved, with the same fields as a flicker. Left out if there was nothing. |
| `animated` | Small flickers left out because they belong to a constant animation or to something that slides |
| `unclear` | Stretches in which a tenth of the screen or more moved for at least half a second, so that a flicker there can go unseen: `start`, `end` and `area`. Left out if there were none. |
| `ended_early` | Why the recording ended before it should have, for example because the page was closed. Left out if it didn't. |
| `command` | `start` and `end` of the command that `kine check` ran |
| `stills` | `at` and `path` inside the clip |
| `clicks` | On a page, and on a Mac if permitted: `at`, `x`, `y` and `right` |
| `visits` | On a page: `at` and `url` of every address it went to |

An `area` is `x`, `y`, `w` and `h`. Areas are rounded out to tiles of 16 by 16 pixels.

On a page, activities, flickers, unclear stretches and clicks can have `on`, the element: `menu "Options" (ul.menu)`, or `inside main (main#app)` for a smaller part of one. It is made to be read, so don't take it apart.

## page.json

A list with one entry for the beginning and one for each time the page settled.

| Field | Meaning |
|---|---|
| `at` | When |
| `url`, `title` | Of the page |
| `elements` | Every visible element that has a role or a name, in the order of the page: `role`, `name`, `selector` and `area`, which is exact here. Empty fields are left out. |

## notes.json

An app that starts kine can add what it knows. `kine show` puts it on the same timeline.

```json
{
  "speech": [{ "at": 3.1, "text": "When I open this menu," }],
  "clicks": [{ "at": 7.0, "on": "\"Settings\" button in Finder", "right": false }]
}
```

## An example

The `timeline.json` of the recording in the [quickstart](/docs/quickstart), with rounded times:

```json
{
  "version": 1,
  "started_at": 1798027278.119,
  "seconds": 2.374,
  "width": 1280,
  "height": 800,
  "scale": 1.0,
  "frames": 4,
  "merged_frames": 0,
  "video_bytes": 43007,
  "audio": [],
  "cpu_seconds": 0.078,
  "activities": [
    { "start": 0.555, "end": 0.873, "frames": 3, "area": { "x": 160, "y": 0, "w": 944, "h": 720 } }
  ],
  "flickers": [
    { "at": 0.833, "seconds": 0.040, "area": { "x": 768, "y": 64, "w": 288, "h": 320 } }
  ],
  "animated": 0,
  "stills": [{ "at": 0.873, "path": "stills/000.873.png" }],
  "clicks": []
}
```
