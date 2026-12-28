//! Files that a project is cut from.

use super::Open;
use crate::{
    app::App,
    error::{AppError, Kind, Result},
    library::probe::names_other_files,
    util::{new_id, Id},
};
use serde::Deserialize;
use snapclutch_media::{Cancel, Info};
use snapclutch_montage::Media;
use snapclutch_sources::Hit;
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Where new media comes from.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum AddFrom {
    File {
        path: PathBuf,
    },
    /// Of the library.
    Clip {
        id: Id,
    },
    Hit {
        hit: Hit,
        video: bool,
    },
}

fn describe(path: &Path, info: &Info) -> Media {
    let video = info.video.as_ref();
    Media {
        id: new_id(),
        name: path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        path: path.to_owned(),
        clip: None,
        kind: match video {
            Some(_) if info.still => "image",
            Some(_) => "video",
            None => "audio",
        }
        .into(),
        duration: info.duration,
        width: video.map_or(0, |video| video.width),
        height: video.map_or(0, |video| video.height),
        fps: video
            .filter(|_| !info.still)
            .map_or(0.0, |video| video.fps as f32),
        sounds: info
            .sounds
            .iter()
            .map(|sound| sound.name.clone().unwrap_or_default())
            .collect(),
    }
}

/// Pictures that every web view and the export can read.
fn is_common_picture(path: &Path) -> bool {
    let extension = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    matches!(
        extension.as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp"
    )
}

impl App {
    /// Brings a file into the project. Its sounds are decoded in the background, which the window follows
    /// in the news.
    pub fn add_media(&self, from: AddFrom) -> Result<Media> {
        let open = self.editor.open()?;
        let media = match from {
            AddFrom::File { path } => self.media_of_file(&open, &path)?,
            AddFrom::Clip { id } => self.media_of_clip(&id)?,
            AddFrom::Hit { hit, video } => {
                let path = self.fetch(&hit, video, &open.files(), &Cancel::default(), |_| ())?;
                let mut media = self.media_of_file(&open, &path)?;
                media.name = hit.title;
                media
            }
        };
        open.add(media.clone());
        open.prepare(&self.handle);
        Ok(media)
    }

    fn media_of_file(&self, open: &Open, path: &Path) -> Result<Media> {
        if !path.is_absolute() || !path.is_file() {
            return Err(Kind::NotFound.into());
        }
        if names_other_files(path)? {
            return Err(AppError::unsupported("a list of files"));
        }
        let ffmpeg = self.ffmpeg()?;
        let mut media = describe(path, &snapclutch_media::probe(&ffmpeg, path)?);
        if media.kind == "image" && !is_common_picture(path) {
            // Such as HEIC from a phone.
            fs::create_dir_all(open.files())?;
            let picture = open.files().join(format!("{}.png", media.id));
            snapclutch_media::convert_picture(&ffmpeg, path, &picture, 0)?;
            media.path = picture;
        }
        if media.kind == "audio" && media.sounds.is_empty() {
            return Err(AppError::unsupported("nothing to see or hear"));
        }
        Ok(media)
    }

    fn media_of_clip(&self, id: &str) -> Result<Media> {
        let clip = self.clip(id)?;
        // The same as in a project that starts with it.
        let media = snapclutch_montage::Project::from_clip(&clip, "")
            .media
            .into_iter()
            .next();
        let media = media.ok_or_else(AppError::not_found)?;
        Ok(Media {
            id: new_id(),
            ..media
        })
    }

    /// What the window shows for a media: the file, or its lighter copy.
    pub fn media_file(&self, id: &str) -> Result<PathBuf> {
        let open = self.editor.open()?;
        let media = open.media(id)?;
        let copy = self.preview_file(&open.project().id, id);
        Ok(if copy.exists() { copy } else { media.path })
    }

    pub fn media_strip(&self, id: &str, count: u32, height: u32) -> Result<Vec<u8>> {
        let open = self.editor.open()?;
        let media = open.media(id)?;
        let name = format!("{}-{id}", open.project().id);
        self.strip(&name, &media.path, media.duration, count, height)
    }

    /// Of what has been decoded so far.
    pub fn media_wave(
        &self,
        id: &str,
        stream: u32,
        stretch: (f64, Option<f64>),
        count: usize,
    ) -> Result<Vec<i16>> {
        let open = self.editor.open()?;
        let name = format!("{id}.{stream}");
        let pcm = open.live.store.begun(&name);
        let pcm = pcm.ok_or_else(AppError::not_found)?;
        let (from, to) = stretch;
        let to = to.unwrap_or_else(|| pcm.duration()).max(from);
        Ok(open.live.store.wave(&name, from, to, count)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use snapclutch_media::{SoundInfo, VideoInfo};

    #[test]
    fn the_window_says_where_media_comes_from() {
        let read = |text| serde_json::from_str::<AddFrom>(text).unwrap();
        assert!(matches!(
            read(r#"{"type":"file","path":"C:/a.mp4"}"#),
            AddFrom::File { .. }
        ));
        assert!(
            matches!(read(r#"{"type":"clip","id":"abc"}"#), AddFrom::Clip { id } if id == "abc")
        );
    }

    #[test]
    fn files_are_described_by_what_is_in_them() {
        let sound = SoundInfo {
            name: Some("Game".into()),
            ..SoundInfo::default()
        };
        let mut info = Info {
            duration: 12.0,
            sounds: vec![sound, SoundInfo::default()],
            ..Info::default()
        };
        let song = describe(Path::new("song.mp3"), &info);
        assert_eq!((song.kind.as_str(), song.name.as_str()), ("audio", "song"));
        assert_eq!(song.sounds, ["Game", ""]);
        info.video = Some(VideoInfo {
            width: 640,
            height: 360,
            fps: 30.0,
            ..VideoInfo::default()
        });
        let video = describe(Path::new("a.mp4"), &info);
        assert_eq!(
            (video.kind.as_str(), video.width, video.fps),
            ("video", 640, 30.0)
        );
        info.still = true;
        assert_eq!(describe(Path::new("a.png"), &info).kind, "image");
        assert!(is_common_picture(Path::new("a.PNG")) && !is_common_picture(Path::new("a.heic")));
    }
}
