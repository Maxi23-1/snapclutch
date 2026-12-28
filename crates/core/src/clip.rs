use crate::{AudioRole, Codec};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClipKind {
    /// Saved from the replay.
    #[default]
    Replay,
    /// A recording that was started and stopped by hand.
    Recording,
    /// Made by the editor or by a compression.
    Export,
    /// Brought in from somewhere else.
    Imported,
    /// A still picture.
    Screenshot,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackInfo {
    /// Place among the audio tracks of the file.
    pub index: u32,
    pub role: Option<AudioRole>,
    pub name: String,
}

/// A video in the library.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Clip {
    pub id: String,
    pub path: PathBuf,
    pub title: String,
    pub kind: ClipKind,
    /// Id of the game, see `GameProfile::id`.
    pub game: Option<String>,
    /// Milliseconds since 1970.
    pub created: u64,
    /// Seconds.
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    pub codec: Codec,
    pub bytes: u64,
    pub tracks: Vec<TrackInfo>,
    pub favorite: bool,
    pub albums: Vec<String>,
    /// Milliseconds since 1970 when it went to the trash. It can still be restored.
    pub trashed: Option<u64>,
    /// Seconds in the clip that were marked while recording, or by an event.
    pub markers: Vec<Marker>,
    /// The project that made it, if it is an export.
    pub project: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Marker {
    pub at: f64,
    pub label: String,
    /// One of the window's colours for bookmarks. The first one is used without it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<u8>,
}
