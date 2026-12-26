//! timeline.json, the contract between recorders and whoever reads a clip.
use crate::analyze::{Activity, Flicker, Rect, Unclear};
use crate::microphone::Switch;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// Times are seconds from the start of the video. Places are pixels of the video.
#[derive(Serialize, Deserialize)]
pub struct Timeline {
    pub version: u32,
    /// Unix time of second 0, to line the clip up with logs.
    pub started_at: f64,
    pub seconds: f64,
    pub width: usize,
    pub height: usize,
    /// Pixels per point: 2 on a Retina display.
    pub scale: f64,
    /// Which display the video shows from when on, on a Mac.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub displays: Vec<Shown>,
    pub frames: usize,
    pub merged_frames: usize,
    pub video_bytes: u64,
    /// The audio tracks of the video, in order.
    pub audio: Vec<Audio>,
    /// When the microphone was switched off. Its track is silent there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub microphone_off: Vec<Span>,
    /// Processor time the recorder used.
    pub cpu_seconds: f64,
    pub activities: Vec<Activity>,
    pub flickers: Vec<Flicker>,
    /// What looked pressed for a moment while it was clicked on a page, and is not a flicker.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub presses: Vec<Flicker>,
    /// What showed for a moment while the pointer moved, and is probably no flicker.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hovers: Vec<Flicker>,
    /// Small flickers left out of `flickers` because they belong to a constant animation or to
    /// something that slides.
    pub animated: usize,
    /// Where movement could have hidden a flicker, and when.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unclear: Vec<Unclear>,
    /// Why the recording ended before it should have.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_early: Option<String>,
    /// The command that `kine check` ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<Ran>,
    pub stills: Vec<Still>,
    pub clicks: Vec<Click>,
    /// The addresses that a recorded page went to.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub visits: Vec<Visit>,
}

#[derive(Serialize, Deserialize)]
pub struct Ran {
    pub start: f64,
    /// When it was done. It may have gone on after the recording.
    pub end: f64,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Span {
    pub start: f64,
    pub end: f64,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Audio {
    System,
    Microphone,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Shown {
    pub at: f64,
    pub id: u32,
    /// Pixels of the video per point of the display.
    pub scale: f64,
    /// The part of the video that it fills.
    pub area: Rect,
}

#[derive(Serialize, Deserialize)]
pub struct Still {
    pub at: f64,
    pub path: String,
}

#[derive(Serialize, Deserialize)]
pub struct Click {
    pub at: f64,
    pub x: f64,
    pub y: f64,
    pub right: bool,
    /// What was there, on a page: `button "Save" (button#save)`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct Visit {
    pub at: f64,
    pub url: String,
}

/// page.json holds one of these for the beginning and each time a recorded page settled.
#[derive(Serialize, Deserialize)]
pub struct Page {
    pub at: f64,
    pub url: String,
    pub title: String,
    pub elements: Vec<Element>,
}

/// Something on a page that has a role or a name, in the order of the page.
#[derive(Clone, Serialize, Deserialize)]
pub struct Element {
    /// As accessibility tools see it, such as `button`. Empty if it has none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub role: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Its tag with a test ID, an ID or its first classes. Empty for plain text.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub selector: String,
    pub area: Rect,
}

impl std::fmt::Display for Element {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let name = if self.name.is_empty() {
            String::new()
        } else {
            format!("{:?}", self.name)
        };
        let selector = match (self.role.is_empty() && name.is_empty(), &self.selector) {
            (true, s) => s.clone(),
            (false, s) if s.contains(['.', '#', '[']) => format!("({s})"),
            _ => String::new(),
        };
        let parts = [self.role.as_str(), &name, &selector];
        let parts: Vec<_> = parts.into_iter().filter(|p| !p.is_empty()).collect();
        f.write_str(&parts.join(" "))
    }
}

/// notes.json: what the app that started a recording knows about it and kine does not.
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Notes {
    pub speech: Vec<Phrase>,
    pub clicks: Vec<NamedClick>,
}

#[derive(Deserialize)]
pub struct Phrase {
    pub at: f64,
    pub text: String,
}

#[derive(Deserialize)]
pub struct NamedClick {
    pub at: f64,
    /// Such as `"Save" button in Finder`.
    pub on: String,
    #[serde(default)]
    pub right: bool,
}

pub fn notes(clip: &Path) -> Result<Notes> {
    match std::fs::read(clip.join("notes.json")) {
        Ok(data) => Ok(serde_json::from_slice(&data)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Notes::default()),
        Err(e) => Err(e.into()),
    }
}

pub fn load(clip: &Path) -> Result<Timeline> {
    read(&clip.join("timeline.json"))
}

pub fn pages(clip: &Path) -> Result<Vec<Page>> {
    read(&clip.join("page.json"))
}

fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let data = std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
    Ok(serde_json::from_slice(&data)?)
}

/// What every recorder is asked for.
pub struct Options {
    pub display: Option<String>,
    /// Show the display that the pointer is on, also when it moves to another.
    pub follow: bool,
    pub seconds: Option<f64>,
    pub until_still: Option<f64>,
    /// Every frame of the display if not given.
    pub max_fps: Option<f64>,
    pub max_stills: usize,
    pub audio: Vec<Audio>,
    /// Says when the microphone is off, if that can change while recording.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub switch: Option<Arc<Switch>>,
    /// A process whose windows are left out of the picture.
    pub exclude: Option<i32>,
    /// Filled when the command that the recording is about is done. Before that, `until_still`
    /// ends nothing.
    pub busy: Option<Arc<OnceLock<Instant>>>,
}

impl Options {
    /// When to stop if nothing changes any more. While a command runs this is always a little
    /// ahead, so that a recorder looks again soon.
    pub fn quiet_by(&self, last_change: Instant) -> Option<Instant> {
        let quiet = Duration::from_secs_f64(self.until_still?);
        let since = match &self.busy {
            None => last_change,
            Some(done) => match done.get() {
                Some(at) => last_change.max(*at),
                None => return Some(Instant::now() + Duration::from_millis(50)),
            },
        };
        Some(since + quiet)
    }
}

/// What a recorder found, next to the files it wrote.
pub struct Recorded {
    pub analyzer: crate::analyze::Analyzer,
    pub started_at: f64,
    pub seconds: f64,
    pub scale: f64,
    pub displays: Vec<Shown>,
    pub width: usize,
    pub height: usize,
    pub filmed: Filmed,
    pub pointer: crate::pointer::Pointer,
    pub clicks: Vec<Click>,
    pub visits: Vec<Visit>,
    pub microphone_off: Vec<Span>,
    pub ended_early: Option<String>,
}

/// What was written while recording.
#[derive(Default)]
pub struct Filmed {
    pub frames: usize,
    /// Changes that share a frame with the next one because encoding fell behind.
    pub merged: usize,
    pub stills: Vec<Still>,
}

pub fn unix_time() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}
