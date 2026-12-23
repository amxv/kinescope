//! timeline.json, the contract between recorders and whoever reads a clip.
use crate::analyze::{Activity, Flicker, Rect};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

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
    /// Processor time the recorder used.
    pub cpu_seconds: f64,
    pub activities: Vec<Activity>,
    pub flickers: Vec<Flicker>,
    /// Small flickers left out of `flickers` because they belong to a constant animation.
    pub animated: usize,
    pub stills: Vec<Still>,
    pub clicks: Vec<Click>,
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
    let path = clip.join("timeline.json");
    let data = std::fs::read(&path).with_context(|| format!("cannot read {}", path.display()))?;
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
    /// A process whose windows are left out of the picture.
    pub exclude: Option<i32>,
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
    pub frames: usize,
    pub merged: usize,
    pub stills: Vec<Still>,
    pub clicks: Vec<Click>,
}

pub fn unix_time() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}
