//! From the replay to a file in the library.

use super::{Full, Session};
use crate::{
    app::App,
    clock::Clock,
    error::{AppError, Kind, Result},
    library::probe,
    names::{self, Parts},
    notice::Notice,
    timing,
    util::{lock, new_id, now_ms, Id},
};
use snapclutch_core::{AudioRole, AudioTrackConfig, Clip, ClipKind, Marker, TrackInfo};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// Files that nobody played a game for.
const SCREEN: &str = "Screen";
/// The folder of edited videos that belong to no game.
const EDITED: &str = "Edited";

/// What a clip was saved for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Why {
    Asked,
    /// Said, or reported by the game.
    ByItself,
}

/// Where the marks are in a stretch that ended at `end` and took `length` seconds.
fn markers(marks: &[(Instant, String)], end: Instant, length: f64) -> Vec<Marker> {
    marks
        .iter()
        .filter_map(|(at, label)| {
            let at = length - end.checked_duration_since(*at)?.as_secs_f64();
            (at >= 0.0).then(|| Marker {
                at,
                label: label.clone(),
                ..Marker::default()
            })
        })
        .collect()
}

/// The sounds of a file, by what was asked for. A sound may be missing if its device was.
pub(super) fn tracks(names: &[String], asked: &[AudioTrackConfig]) -> Vec<TrackInfo> {
    let asked: Vec<&AudioTrackConfig> = asked.iter().filter(|track| track.enabled).collect();
    let by_name = |name: &str| {
        let name = name.to_lowercase();
        match name.as_str() {
            "game" => Some(AudioRole::Game),
            "microphone" | "mic" => Some(AudioRole::Mic),
            "system" | "computer" => Some(AudioRole::System),
            _ => None,
        }
    };
    names
        .iter()
        .enumerate()
        .map(|(index, name)| TrackInfo {
            index: index as u32,
            role: if names.len() == asked.len() {
                Some(asked[index].role)
            } else {
                by_name(name)
            },
            name: name.clone(),
        })
        .collect()
}

impl App {
    /// A free name in the folder of the game. It counts as unfinished until it is a clip.
    pub fn new_clip_path(&self, game: Option<&(Id, String)>, ext: &str) -> Result<PathBuf> {
        let name = game.map_or(SCREEN, |(_, name)| name.as_str());
        self.new_path(Some(name), name, ext)
    }

    /// Without a game it is something that was edited, which is known by its title.
    pub fn new_path(&self, game: Option<&str>, title: &str, ext: &str) -> Result<PathBuf> {
        let settings = self.settings();
        let mut folder = self.clips_folder();
        if settings.folder_per_game {
            let own = names::safe(game.unwrap_or(EDITED));
            folder.push(if own.is_empty() { SCREEN } else { &own });
        }
        fs::create_dir_all(&folder)?;
        let parts = Parts {
            game: game.unwrap_or(title),
            title,
            clock: Clock::now(),
        };
        let name = names::fill(&settings.file_name, &parts);
        let mut state = lock(&self.recorder.state);
        let is_taken = |path: &Path| state.unfinished.contains(path) || path.exists();
        let path = names::free_path(&folder, &name, ext, is_taken);
        state.unfinished.insert(path.clone());
        Ok(path)
    }

    pub fn path_is_finished(&self, path: &Path) {
        lock(&self.recorder.state).unfinished.remove(path);
    }

    /// Writes the last seconds of the replay, or all of it. Blocks until the clip is in the library.
    pub fn save_clip(&self, seconds: Option<u32>, why: Why) -> Result<Clip> {
        let result = self.save_replay(seconds);
        match &result {
            Ok(clip) => {
                self.give_notice(Notice::ClipSaved(clip.duration));
                self.keep_storage_limit_aside();
            }
            Err(error) if why == Why::Asked => {
                self.give_notice(if error.kind == Kind::NothingRecorded {
                    Notice::NothingRecorded
                } else {
                    Notice::Failed
                });
            }
            Err(_) => {}
        }
        result
    }

    fn save_replay(&self, seconds: Option<u32>) -> Result<Clip> {
        let asked = Instant::now();
        let session = self.recorder.session().ok_or(Kind::NothingRecorded)?;
        let path = self.new_clip_path(session.wish.game.as_ref(), "mp4")?;
        let watch = {
            let title = self.title_for(session.wish.game.as_ref());
            self.watch_save(&path, &session.recorder.stats(), seconds, title)
        };
        lock(&self.recorder.state).saves += 1;
        let saved = session
            .recorder
            .save_replay(seconds.map(|seconds| seconds as f32), &path);
        let clip = saved.map_err(AppError::from).and_then(|saved| {
            let mut state = lock(&self.recorder.state);
            let found = markers(&state.marks, asked, saved.duration);
            // Older ones will not be in any clip.
            let keep = Duration::from_secs(session.wish.config.replay_seconds.into());
            if state.full.is_none() {
                state.marks.retain(|(at, _)| at.elapsed() < keep);
            }
            drop(state);
            self.keep_file(&session, &path, ClipKind::Replay, found)
        });
        self.path_is_finished(&path);
        lock(&self.recorder.state).saves -= 1;
        watch.ended(&clip);
        timing::note(|| format!("clip saved in {} ms", asked.elapsed().as_millis()));
        clip
    }

    /// Ends the full recording and puts it into the library.
    pub(super) fn keep_full(&self, session: &Session, full: &Full) -> Result<()> {
        let saved = session.recorder.stop_recording()?;
        let ended = Instant::now();
        let mut found = markers(&lock(&self.recorder.state).marks, ended, saved.duration);
        let begun = ended.duration_since(full.since).as_secs_f64();
        found.retain(|marker| marker.at >= (saved.duration - begun).min(0.0));
        self.keep_file(session, &full.path, ClipKind::Recording, found)?;
        self.give_notice(Notice::RecordingSaved);
        self.keep_storage_limit_aside();
        Ok(())
    }

    fn keep_file(
        &self,
        session: &Session,
        path: &Path,
        kind: ClipKind,
        markers: Vec<Marker>,
    ) -> Result<Clip> {
        let config = &session.wish.config;
        let info = probe::read(path)?;
        let clip = Clip {
            id: new_id(),
            path: path.to_owned(),
            title: self.title_for(session.wish.game.as_ref()),
            kind,
            game: session.wish.game.as_ref().map(|(id, _)| id.clone()),
            created: now_ms(),
            duration: info.duration,
            width: info.width,
            height: info.height,
            fps: config.fps as f32,
            codec: config.codec,
            bytes: fs::metadata(path)?.len(),
            tracks: tracks(&info.sounds, &config.audio),
            markers,
            ..Clip::default()
        };
        self.add_clip(clip.clone())?;
        Ok(clip)
    }

    pub(super) fn title_for(&self, game: Option<&(Id, String)>) -> String {
        game.map_or_else(|| self.word("screen"), |(_, name)| name.clone())
    }

    pub fn take_screenshot(&self) -> Result<Clip> {
        let result = self.save_screenshot();
        self.give_notice(match &result {
            Ok(_) => Notice::ScreenshotSaved,
            Err(error) if error.kind == Kind::NothingRecorded => Notice::NothingRecorded,
            Err(_) => Notice::Failed,
        });
        result
    }

    fn save_screenshot(&self) -> Result<Clip> {
        let session = self.recorder.session().ok_or(Kind::NothingRecorded)?;
        let game = session.wish.game.as_ref();
        let path = self.new_clip_path(game, "png")?;
        let taken = session.recorder.screenshot(&path).map_err(AppError::from);
        let clip = taken.and_then(|()| {
            let info = probe::read(&path)?;
            let clip = Clip {
                id: new_id(),
                path: path.clone(),
                title: self.title_for(game),
                kind: ClipKind::Screenshot,
                game: game.map(|(id, _)| id.clone()),
                created: now_ms(),
                width: info.width,
                height: info.height,
                bytes: fs::metadata(&path)?.len(),
                ..Clip::default()
            };
            self.add_clip(clip.clone())?;
            Ok(clip)
        });
        self.path_is_finished(&path);
        clip
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_become_places_in_the_clip() {
        let end = Instant::now();
        let ago = |seconds| end - Duration::from_secs(seconds);
        let marks = [
            (ago(40), "too early".to_owned()),
            (ago(10), "goal".to_owned()),
            (end + Duration::from_secs(1), "too late".to_owned()),
        ];
        let found = markers(&marks, end, 30.0);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].at, found[0].label.as_str()), (20.0, "goal"));
    }

    #[test]
    fn sounds_keep_their_role() {
        let asked =
            [AudioRole::Game, AudioRole::Mic, AudioRole::System].map(|role| AudioTrackConfig {
                role,
                enabled: role != AudioRole::System,
                ..AudioTrackConfig::default()
            });
        let names = |names: &[&str]| {
            names
                .iter()
                .map(|name| (*name).to_owned())
                .collect::<Vec<_>>()
        };
        let found = tracks(&names(&["Rocket League", "Headset"]), &asked);
        let roles: Vec<_> = found.iter().map(|track| track.role).collect();
        assert_eq!(roles, [Some(AudioRole::Game), Some(AudioRole::Mic)]);
        // The game made no sound yet, so only names help.
        let found = tracks(&names(&["Microphone"]), &asked);
        assert_eq!(found[0].role, Some(AudioRole::Mic));
        assert_eq!(tracks(&names(&["?"]), &asked)[0].role, None);
    }
}
