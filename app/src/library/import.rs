//! Takes in files that Snapclutch did not make.

use super::{
    probe,
    scan::{self, Found},
};
use crate::{
    app::App,
    error::{AppError, Kind, Result},
    names,
    util::{new_id, now_ms},
};
use snapclutch_core::{Clip, ClipKind, Codec, TrackInfo};
use std::{
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

/// The folder for clips that belong to no game.
const FOLDER: &str = "Imported";

impl App {
    /// A clip for a file in our folder that the library does not know. `None` if it cannot be read.
    pub(super) fn take_stock(&self, file: &Found) -> Option<Clip> {
        let mut clip = match self.examine(&file.path) {
            Ok(clip) => clip,
            Err(error) => {
                eprintln!("{} is no clip: {error:?}", file.path.display());
                return None;
            }
        };
        clip.created = file.changed;
        let folder = file.path.parent().and_then(Path::file_name);
        clip.game = folder.and_then(|name| self.games.id_by_folder(&name.to_string_lossy()));
        Some(clip)
    }

    /// Finds out what is in a file. Fast for most, and with FFmpeg for the rest.
    pub fn examine(&self, path: &Path) -> Result<Clip> {
        let mut clip = Clip {
            id: new_id(),
            path: path.to_owned(),
            title: path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            kind: if scan::is_picture(path) {
                ClipKind::Screenshot
            } else {
                ClipKind::Imported
            },
            created: now_ms(),
            bytes: fs::metadata(path)?.len(),
            ..Clip::default()
        };
        let track = |(index, name): (usize, String)| TrackInfo {
            index: index as u32,
            role: None,
            name,
        };
        if let Ok(found) = probe::read(path) {
            (clip.width, clip.height) = (found.width, found.height);
            (clip.duration, clip.fps) = (found.duration, found.fps);
            clip.codec = found.codec.unwrap_or(Codec::H264);
            clip.tracks = found.sounds.into_iter().enumerate().map(track).collect();
            return Ok(clip);
        }
        let info = snapclutch_media::probe(&self.ffmpeg()?, path)?;
        let video = info.video.ok_or(Kind::Unsupported)?;
        (clip.width, clip.height) = (video.width, video.height);
        (clip.duration, clip.fps) = (info.duration, video.fps as f32);
        clip.codec = video.known_codec().unwrap_or(Codec::H264);
        let names = info.sounds.into_iter();
        let names = names.map(|sound| sound.name.unwrap_or_default());
        clip.tracks = names.enumerate().map(track).collect();
        Ok(clip)
    }

    /// Brings files into the library. On the same disk this takes no space, because both names stand for
    /// the same file, and deleting one leaves the other.
    pub fn import_clips(&self, paths: &[PathBuf]) -> Result<Vec<Clip>> {
        let mut files = Vec::new();
        for path in paths {
            if path.is_dir() {
                files.extend(
                    scan::list(path)
                        .unwrap_or_default()
                        .into_iter()
                        .map(|f| f.path),
                );
            } else if scan::is_clip(path) {
                files.push(path.clone());
            }
        }
        let mut clips = Vec::new();
        let mut last = None;
        for file in &files {
            match self.import(file) {
                Ok(clip) => clips.push(clip),
                Err(error) => last = Some(error),
            }
        }
        if clips.is_empty() {
            return Err(last.unwrap_or_else(|| AppError::unsupported("no video or picture")));
        }
        self.add_clips(clips.clone())?;
        self.keep_storage_limit_aside();
        Ok(clips)
    }

    fn import(&self, file: &Path) -> Result<Clip> {
        let mut clip = self.examine(file)?;
        let folder = self.clips_folder();
        let changed = fs::metadata(file)?.modified().ok();
        let changed = changed.and_then(|time| time.duration_since(UNIX_EPOCH).ok());
        clip.created = changed.map_or_else(now_ms, |time| time.as_millis() as u64);
        if !file.starts_with(&folder) {
            let folder = folder.join(FOLDER);
            fs::create_dir_all(&folder)?;
            let ext = file.extension().unwrap_or_default().to_string_lossy();
            clip.path = names::free_path(&folder, &names::safe(&clip.title), &ext, Path::exists);
            snapclutch_studio::link_or_copy(file, &clip.path)?;
        }
        Ok(clip)
    }

    /// Takes over a file that we made ourselves and that is in place already.
    pub fn adopt(&self, path: &Path, change: impl FnOnce(&mut Clip)) -> Result<Clip> {
        let mut clip = self.examine(path)?;
        change(&mut clip);
        self.add_clip(clip.clone())?;
        Ok(clip)
    }
}
