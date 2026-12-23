# The clip format

A clip is a folder. `kine record` creates it, and any program may read it.

| File | Holds |
|---|---|
| `video.mp4` | H.264 with the real time of every frame, so the frame rate varies. Audio tracks follow in the order of `audio`. |
| `timeline.json` | What happened, described below. Written last: a folder without it is unfinished. |
| `stills/` | PNG pictures of the screen each time it settled, named after the second. At most 200. |
| `notes.json` | Optional, from the app that started kine. |

Times are seconds from the start of the video. Places are pixels of the video, from the top left. Fields may be added, and readers should ignore those they do not know. `version` changes when a field is removed or changes its meaning.

## timeline.json

| Field | Meaning |
|---|---|
| `version` | 1 |
| `started_at` | Unix time of second 0. Add a time from the clip to find it in a log. |
| `seconds` | Length |
| `width`, `height` | Size of the video |
| `scale` | Pixels per point: 2 on a Retina display |
| `frames` | Frames in the video, one for each change |
| `merged_frames` | Changes that share a frame with the next one because encoding fell behind |
| `video_bytes` | Size of the video |
| `audio` | The audio tracks in order: `system`, `microphone` |
| `cpu_seconds` | Processor time of the recorder |
| `activities` | Stretches in which the screen kept changing, separated by 0.3 quiet seconds: `start`, `end`, `frames` and `area` |
| `flickers` | What changed and returned to what it was within 150 ms: `at`, `seconds` and `area` |
| `animated` | Small flickers left out because they belong to a constant animation |
| `stills` | `at` and `path` inside the clip |
| `clicks` | On a Mac, if permitted: `at`, `x`, `y` and `right` |

An `area` is `x`, `y`, `w` and `h`. Areas are rounded out to tiles of 16 by 16 pixels.

## notes.json

An app that starts kine can add what it knows. `kine show` puts it on the same timeline.

```json
{
  "speech": [{ "at": 3.1, "text": "When I open this menu," }],
  "clicks": [{ "at": 7.0, "on": "\"Settings\" button in Finder", "right": false }]
}
```

## Events

With `--events`, `kine record` prints one JSON object per line. `ready` comes when the first frame is in, `complete` when the clip can be read. Both have the folder in `clip`. An error goes to stderr with exit status 1, and leaves no folder behind.
