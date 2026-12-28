//! From the replay to a file in the library.

use super::{state::Full, Control, Session};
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
use snapclutch_snip::Picture;
use std::{
    collections::HashSet,
    fs,
    io::ErrorKind,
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

/// The first of `folders` that `write` works with, and whether it is another than the first. The first error counts,
/// because that folder is the one that the user knows.
fn first_that_works<T>(
    folders: &[PathBuf],
    mut write: impl FnMut(&Path) -> Result<T>,
) -> Result<(T, bool)> {
    let mut problem = None;
    for (at, folder) in folders.iter().enumerate() {
        if folders[..at].contains(folder) {
            continue;
        }
        match write(folder) {
            Ok(written) => return Ok((written, at > 0)),
            // Another folder does not help.
            Err(error) if error.kind == Kind::NothingRecorded => return Err(error),
            Err(error) => _ = problem.get_or_insert(error),
        }
    }
    Err(problem.unwrap_or_else(AppError::not_found))
}

/// As long as it lives, the app does not end.
pub(super) struct Saving<'a>(&'a Control);

impl Drop for Saving<'_> {
    fn drop(&mut self) {
        lock(&self.0.state).saves -= 1;
    }
}

impl Control {
    fn saving(&self) -> Saving<'_> {
        lock(&self.state).saves += 1;
        Saving(self)
    }

    /// Finds a path and keeps others from taking it too. `find` may ask a disk that takes its time, so nobody has to
    /// wait for it.
    fn reserve(&self, find: impl Fn(&HashSet<PathBuf>) -> PathBuf) -> PathBuf {
        loop {
            let unfinished = lock(&self.state).unfinished.clone();
            let path = find(&unfinished);
            if lock(&self.state).unfinished.insert(path.clone()) {
                return path;
            }
        }
    }
}

impl App {
    /// A free name in the folder of the game. It counts as unfinished until it is a clip.
    pub fn new_clip_path(&self, game: Option<&(Id, String)>, ext: &str) -> Result<PathBuf> {
        self.new_clip_path_in(&self.clips_folder(), game, ext)
    }

    pub(super) fn new_clip_path_in(
        &self,
        root: &Path,
        game: Option<&(Id, String)>,
        ext: &str,
    ) -> Result<PathBuf> {
        let name = game.map_or(SCREEN, |(_, name)| name.as_str());
        self.new_path_in(root, Some(name), name, ext)
    }

    /// Without a game it is something that was edited, which is known by its title.
    pub fn new_path(&self, game: Option<&str>, title: &str, ext: &str) -> Result<PathBuf> {
        self.new_path_in(&self.clips_folder(), game, title, ext)
    }

    fn new_path_in(
        &self,
        root: &Path,
        game: Option<&str>,
        title: &str,
        ext: &str,
    ) -> Result<PathBuf> {
        let settings = self.settings();
        let mut folder = root.to_owned();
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
        Ok(self.recorder.reserve(|unfinished| {
            let is_taken = |path: &Path| unfinished.contains(path) || path.exists();
            names::free_path(&folder, &name, ext, is_taken)
        }))
    }

    /// Runs `write` with the folder of the clips. If that does not work, as when its disk is not there or full, with
    /// others that are likely to be there, because what is written cannot be had again. The file is `elsewhere` then.
    pub(super) fn in_first_folder<T>(
        &self,
        write: impl FnMut(&Path) -> Result<T>,
    ) -> Result<(T, bool)> {
        let folders = [
            self.clips_folder(),
            self.paths.videos.clone(),
            self.paths.root.join("clips"),
        ];
        let written = first_that_works(&folders, write);
        if let Ok((_, elsewhere)) = &written {
            let before = std::mem::replace(&mut lock(&self.recorder.state).elsewhere, *elsewhere);
            if before != *elsewhere {
                self.announce_recording();
            }
        }
        written
    }

    pub fn path_is_finished(&self, path: &Path) {
        lock(&self.recorder.state).unfinished.remove(path);
    }

    /// Writes the last seconds of the replay, or all of it. Blocks until the clip is in the library.
    pub fn save_clip(&self, seconds: Option<u32>, why: Why) -> Result<Clip> {
        let result = self.save_replay(seconds);
        match &result {
            Ok(clip) => {
                self.give_notice(if lock(&self.recorder.state).elsewhere {
                    Notice::SavedElsewhere
                } else {
                    Notice::ClipSaved(clip.duration)
                });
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
        let _saving = self.recorder.saving();
        let source = lock(&self.recorder.state).source(seconds);
        let (session, ended) = source.ok_or(Kind::NothingRecorded)?;
        // Before anything that a disk can make slow: the moment of the key counts.
        let snapshot = session
            .recorder
            .snapshot(seconds.map(|seconds| seconds as f32))?;
        let end = ended.unwrap_or_else(Instant::now);
        let marks = {
            let mut state = lock(&self.recorder.state);
            // Older ones will not be in any clip.
            let keep =
                Duration::from_secs(session.wish.config.replay_seconds.into()) + end.elapsed();
            state.marks.retain(|(at, _)| at.elapsed() < keep);
            state.marks.clone()
        };
        let game = session.wish.game.as_ref();
        let watch = self.watch_save(&session.recorder.stats(), seconds, self.title_for(game));
        let written = self.in_first_folder(|folder| {
            let path = self.new_clip_path_in(folder, game, "mp4")?;
            watch.writes_to(&path);
            snapshot.save(&path).map_err(|error| {
                eprintln!("could not write {}: {error}", path.display());
                self.path_is_finished(&path);
                match error.kind() {
                    ErrorKind::InvalidData => Kind::NothingRecorded.into(),
                    _ => AppError::from(error),
                }
            })
        });
        // It holds on to memory, and the rest takes a while.
        drop(snapshot);
        let clip = written.and_then(|(saved, _)| {
            let found = markers(&marks, end, saved.duration);
            let clip = self.keep_file(&session, &saved.path, ClipKind::Replay, found);
            self.path_is_finished(&saved.path);
            clip
        });
        watch.ended(&clip);
        timing::note(|| format!("clip saved in {} ms", asked.elapsed().as_millis()));
        clip
    }

    /// Ends the full recording and puts it into the library.
    pub(super) fn keep_full(&self, session: &Session, full: &Full) -> Result<Clip> {
        let saved = session.recorder.stop_recording()?;
        let mut marks = full.marks.clone();
        for mark in &mut marks {
            mark.at = mark.at.min(saved.duration);
        }
        let clip = self.keep_file(session, &full.path, ClipKind::Recording, marks)?;
        self.keep_storage_limit_aside();
        Ok(clip)
    }

    /// What the recorder sees right now, also as PNG.
    pub fn recorded_picture(&self) -> Result<(Picture, Vec<u8>)> {
        let session = self.recorder.session().ok_or(Kind::NothingRecorded)?;
        let file = self.paths.temporary().join(format!("{}.png", new_id()));
        let taken = session.recorder.screenshot(&file).map_err(AppError::from);
        let png = taken.and_then(|()| Ok(fs::read(&file)?));
        let _ = fs::remove_file(&file);
        let png = png?;
        Ok((Picture::from_png(&png)?, png))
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
        self.forecast_later(&clip);
        Ok(clip)
    }

    pub fn title_for(&self, game: Option<&(Id, String)>) -> String {
        game.map_or_else(|| self.word("screen"), |(_, name)| name.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::TestFolder;

    #[test]
    fn a_clip_goes_where_it_can() {
        let place = TestFolder::new();
        let broken = place.0.join("a file");
        fs::write(&broken, "x").unwrap();
        let write = |folder: &Path| -> Result<PathBuf> {
            fs::create_dir_all(folder)?;
            let path = folder.join("clip.mp4");
            fs::write(&path, "clip")?;
            Ok(path)
        };
        let good = place.0.join("good");
        let (path, elsewhere) = first_that_works(&[good.clone(), broken.clone()], write).unwrap();
        assert!(path.exists() && !elsewhere);
        let unusable = broken.join("below");
        let folders = [unusable.clone(), unusable.clone(), good];
        let (path, elsewhere) = first_that_works(&folders, write).unwrap();
        assert!(path.exists() && elsewhere);
        // The user hears about the folder they chose.
        let mut tried = Vec::new();
        let result = first_that_works(&[unusable.clone(), broken.clone()], |folder| {
            tried.push(folder.to_owned());
            Err::<(), _>(AppError::other(tried.len()))
        });
        assert_eq!(result.unwrap_err(), AppError::other(1));
        assert_eq!(tried, [unusable, broken]);
        let mut tries = 0;
        let nothing = first_that_works(&folders, |_| {
            tries += 1;
            Err::<(), AppError>(Kind::NothingRecorded.into())
        });
        assert!(nothing.is_err() && tries == 1);
    }

    #[test]
    fn a_name_is_only_given_once() {
        let control = Control::default();
        let find = |unfinished: &HashSet<PathBuf>| {
            // Nobody else is kept waiting meanwhile, and whoever is faster gets it.
            let mut state = control.state.try_lock().unwrap();
            state.unfinished.insert("a.mp4".into());
            names::free_path(Path::new(""), "a", "mp4", |path| unfinished.contains(path))
        };
        assert_eq!(control.reserve(find), Path::new("a (2).mp4"));
    }

    #[test]
    fn a_save_that_fails_does_not_keep_the_app_from_ending() {
        let control = Control::default();
        let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _saving = control.saving();
            assert_eq!(lock(&control.state).saves, 1);
            std::panic::resume_unwind(Box::new(()));
        }));
        assert!(failed.is_err());
        assert_eq!(lock(&control.state).saves, 0);
    }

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
