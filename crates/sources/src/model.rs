use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// A place sounds and videos come from. `Link` covers anything the user pasted that no other source owns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceId {
    YouTube,
    YouTubeMusic,
    TikTok,
    Instagram,
    Spotify,
    Tidal,
    Deezer,
    SoundCloud,
    MyInstants,
    Voicemod,
    Link,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceInfo {
    pub id: SourceId,
    pub name: &'static str,
    pub has_trending: bool,
    /// Its hits are videos. The music services can still answer [`Want::Video`], if the song has one.
    pub has_video: bool,
    /// Without it only pasted links work, because the site hides its search from strangers.
    pub has_search: bool,
}

/// A picture found online.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageHit {
    /// Name of the place it was found at.
    pub source: String,
    pub id: String,
    pub title: String,
    pub author: Option<String>,
    /// `None` if nobody says so. It most likely belongs to somebody then.
    pub license: Option<String>,
    pub page_url: String,
    pub thumbnail: String,
    /// The full picture, for `Sources::fetch_image`.
    pub url: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImagePage {
    pub hits: Vec<ImageHit>,
    /// The next page number, if there is one.
    pub next: Option<u32>,
}

/// A downloaded picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub bytes: Vec<u8>,
    /// Its media type, as told by its content: PNG, JPEG, GIF, WebP, AVIF or BMP.
    pub mime: &'static str,
}

/// What to download of a hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Want {
    Sound,
    Video {
        /// Of the shorter side, so that 1080 means the same for upright videos. If there is nothing
        /// that small, the smallest is taken.
        max_height: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    pub source: SourceId,
    pub id: String,
    pub title: String,
    pub author: Option<String>,
    /// Seconds.
    pub duration: Option<f32>,
    pub page_url: String,
    /// Set when the audio can be streamed directly, for previews.
    pub audio_url: Option<String>,
    pub thumbnail: Option<String>,
    pub license: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchPage {
    pub hits: Vec<Hit>,
    /// The next page number, if there is one.
    pub next: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Fetched {
    pub path: PathBuf,
    /// The sound of a video whose own file has none. Both start at the same moment, and joining them
    /// needs no conversion.
    pub sound: Option<PathBuf>,
    pub hit: Hit,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportTrack {
    pub title: String,
    pub artist: Option<String>,
    /// Seconds.
    pub duration: Option<f32>,
    pub thumbnail: Option<String>,
    /// `None` means the service only gave metadata: use `Sources::match_track`.
    pub hit: Option<Hit>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LinkKind {
    Single,
    Playlist,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkImport {
    /// Display name, e.g. "YouTube" or "Spotify".
    pub service: String,
    pub kind: LinkKind,
    pub title: String,
    pub thumbnail: Option<String>,
    pub tracks: Vec<ImportTrack>,
    /// The service only exposed part of the list.
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Match {
    pub hit: Hit,
    /// 0 to 1.
    pub confidence: f32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolsStatus {
    /// yt-dlp version.
    pub ytdlp: Option<String>,
    /// JavaScript runtime name and version, e.g. "quickjs-ng 0.19.0".
    pub js_runtime: Option<String>,
    /// yt-dlp and what it needs. FFmpeg is not part of that.
    pub ready: bool,
    /// FFmpeg version, see `Sources::ffmpeg`.
    pub ffmpeg: Option<String>,
}
