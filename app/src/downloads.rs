//! Sounds and videos from the web, into the library or to be looked at first.

use crate::{
    app::{self, App},
    error::{AppError, Kind, Result},
    jobs::{Finished, JobKind},
    names,
    paths::remove,
    util::{aside, lock, new_id, Id},
};
use serde::Serialize;
use snapclutch_core::ClipKind;
use snapclutch_media::Cancel;
use snapclutch_sources::{Hit, SearchPage, SourceId, Want};
use std::{
    collections::VecDeque,
    fs::{self, File},
    io::ErrorKind,
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
    time::Duration,
};

/// Of the shorter side. More is hard to tell apart in a clip and takes long to fetch.
const LINES: u32 = 1080;
/// Good enough to see whether it is the right one.
const LINES_TO_LOOK_AT: u32 = 480;
/// Files that were looked at and may be looked at again.
const MOST_LOOKED_AT: usize = 8;
/// Songs of a playlist that are looked up when only their names are known.
const MOST_SONGS: usize = 25;
/// Folders in the clips folder.
const VIDEOS: &str = "Downloads";
const SOUNDS: &str = "Sounds";
/// Sites change often, and so does the program that knows them.
const TOOLS_AGE: Duration = Duration::from_secs(3 * 24 * 60 * 60);

#[derive(Default)]
pub struct Downloads {
    looked_at: Mutex<VecDeque<LookedAt>>,
    /// Ends the preview that is being fetched.
    looking: Mutex<Cancel>,
}

struct LookedAt {
    id: Id,
    of: (SourceId, String, bool),
    path: PathBuf,
}

/// What a pasted link leads to.
#[derive(Clone, Debug, Serialize)]
pub struct Resolved {
    title: String,
    hits: Vec<Hit>,
}

/// A download in progress. It has a hidden folder of its own, so that nobody takes half of it for a clip, and
/// whatever goes wrong leaves nothing behind.
struct Desk(PathBuf);

/// How the hidden folders are called.
const DESK: &str = ".download-";

impl Desk {
    fn new(folder: &Path) -> Result<Self> {
        let desk = folder.join(format!("{DESK}{}", new_id()));
        fs::create_dir_all(&desk)?;
        Ok(Self(desk))
    }

    /// Hands the finished file over, under a name that no other file has.
    fn hand_over(&self, file: &Path, folder: &Path) -> Result<PathBuf> {
        let stem = file.file_stem().unwrap_or_default().to_string_lossy();
        let ext = file.extension().unwrap_or_default().to_string_lossy();
        loop {
            let to = names::free_path(folder, &stem, &ext, Path::exists);
            // Two downloads may end at the same time, but only one can make the file.
            match File::create_new(&to) {
                Ok(_) => {}
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error.into()),
            }
            return match fs::rename(file, &to) {
                Ok(()) => Ok(to),
                Err(error) => {
                    let _ = fs::remove_file(to);
                    Err(error.into())
                }
            };
        }
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = remove(&self.0);
    }
}

/// Deletes what downloads left that ended with the computer or the app.
fn clear_desks(folder: &Path) {
    const OLD: Duration = Duration::from_secs(24 * 60 * 60);
    for desk in fs::read_dir(folder).into_iter().flatten().flatten() {
        let is_desk = desk.file_name().to_string_lossy().starts_with(DESK);
        let changed = desk.metadata().and_then(|about| about.modified()).ok();
        let age = changed.and_then(|changed| changed.elapsed().ok());
        if is_desk && age.is_some_and(|age| age > OLD) {
            let _ = remove(&desk.path());
        }
    }
}

/// Puts pictures and sound into one file without converting anything.
fn join(ffmpeg: &Path, video: &Path, sound: &Path) -> Result<PathBuf> {
    // Sound that fits into an MP4 almost always comes with a video that does.
    let is_mp4 = |path: &Path| {
        let extension = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        matches!(extension.as_str(), "mp4" | "m4a" | "m4v" | "mov")
    };
    let extension = if is_mp4(video) && is_mp4(sound) {
        "mp4"
    } else {
        "mkv"
    };
    let joined = video.with_extension(format!("joined.{extension}"));
    let mut command = Command::new(ffmpeg);
    command
        .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y", "-i"])
        .arg(video);
    command.arg("-i").arg(sound);
    command.args([
        "-map",
        "0:v:0",
        "-map",
        "1:a:0",
        "-c",
        "copy",
        "-movflags",
        "+faststart",
    ]);
    command.arg(&joined);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command.output()?;
    if !output.status.success() {
        return Err(AppError::other(
            String::from_utf8_lossy(&output.stderr).trim(),
        ));
    }
    fs::remove_file(video)?;
    fs::remove_file(sound)?;
    let path = video.with_extension(extension);
    fs::rename(joined, &path)?;
    Ok(path)
}

impl App {
    pub async fn search(&self, source: SourceId, query: &str, page: u32) -> Result<SearchPage> {
        let sources = self.sources();
        // Nothing typed yet shows what is popular.
        let found = if query.trim().is_empty() {
            sources.trending(source, page).await
        } else {
            sources.search(source, query, page).await
        };
        Ok(found?)
    }

    pub async fn resolve(&self, url: &str) -> Result<Resolved> {
        let sources = self.sources();
        let link = sources.resolve(url, |_| ()).await?;
        let mut hits = Vec::new();
        let mut looked_up = 0;
        for track in link.tracks {
            let hit = match &track.hit {
                Some(hit) => Some(hit.clone()),
                // Some services only say what a song is called.
                None if looked_up < MOST_SONGS => {
                    looked_up += 1;
                    let found = sources.match_track(&track).await.unwrap_or_default();
                    found.into_iter().next().map(|found| found.hit)
                }
                None => None,
            };
            hits.extend(hit);
        }
        if hits.is_empty() {
            return Err(Kind::NotFound.into());
        }
        Ok(Resolved {
            title: link.title,
            hits,
        })
    }

    /// Downloads a hit into a folder. Not on a thread of the runtime.
    pub fn fetch(
        &self,
        hit: &Hit,
        video: bool,
        folder: &Path,
        cancel: &Cancel,
        progress: impl Fn(f32) + Send + Sync,
    ) -> Result<PathBuf> {
        self.fetch_with(
            hit,
            if video { Some(LINES) } else { None },
            folder,
            cancel,
            progress,
        )
    }

    fn fetch_with(
        &self,
        hit: &Hit,
        lines: Option<u32>,
        folder: &Path,
        cancel: &Cancel,
        progress: impl Fn(f32) + Send + Sync,
    ) -> Result<PathBuf> {
        self.refresh_old_tools();
        let desk = Desk::new(folder)?;
        let want = lines.map_or(Want::Sound, |max_height| Want::Video { max_height });
        let sources = self.sources();
        let fetched = self.wait_for(sources.fetch(hit, &desk.0, want, progress), cancel)?;
        let whole = match fetched.sound {
            Some(sound) => join(&self.ffmpeg()?.path, &fetched.path, &sound)?,
            None => fetched.path,
        };
        desk.hand_over(&whole, folder)
    }

    /// For the start.
    pub fn clear_downloads(&self) {
        for folder in [VIDEOS, SOUNDS] {
            clear_desks(&self.clips_folder().join(folder));
        }
    }

    /// Into the library if it is a video, and into a folder next to it if it is only a sound.
    pub fn download(&self, hit: Hit, video: bool) -> Id {
        self.start_job(JobKind::Download, hit.title.clone(), move |app, tracker| {
            let folder = app.clips_folder().join(if video { VIDEOS } else { SOUNDS });
            let progress = |done| tracker.progress(done);
            let path = app.fetch(&hit, video, &folder, &tracker.cancel, progress)?;
            let mut finished = Finished {
                files: vec![path.clone()],
                ..Finished::default()
            };
            if video {
                let clip = app.adopt(&path, |clip| {
                    clip.kind = ClipKind::Imported;
                    clip.title = hit.title;
                })?;
                finished.clips.push(clip.id);
                app.keep_storage_limit_aside();
            }
            Ok(finished)
        })
    }

    /// Fetches something to be looked at and answers with its address. Only the last one asked for counts.
    pub fn look_at(&self, hit: &Hit, video: bool) -> Result<String> {
        let cancel = Cancel::default();
        std::mem::replace(&mut *lock(&self.downloads.looking), cancel.clone()).cancel();
        let of = (hit.source, hit.id.clone(), video);
        let address = |id: &str| format!("temporary/{id}");
        if let Some(known) = lock(&self.downloads.looked_at)
            .iter()
            .find(|known| known.of == of)
        {
            return Ok(address(&known.id));
        }
        let id = new_id();
        let folder = self.paths.looked_at().join(&id);
        let lines = video.then_some(LINES_TO_LOOK_AT);
        let path = self
            .fetch_with(hit, lines, &folder, &cancel, |_| ())
            .inspect_err(|_| {
                let _ = remove(&folder);
            })?;
        let mut looked_at = lock(&self.downloads.looked_at);
        looked_at.push_back(LookedAt {
            id: id.clone(),
            of,
            path,
        });
        while looked_at.len() > MOST_LOOKED_AT {
            let old = looked_at.pop_front();
            if let Some(folder) = old.as_ref().and_then(|old| old.path.parent()) {
                let _ = remove(folder);
            }
        }
        Ok(address(&id))
    }

    pub fn fetched_file(&self, id: &str) -> Result<PathBuf> {
        let looked_at = lock(&self.downloads.looked_at);
        let known = looked_at.iter().find(|known| known.id == id);
        known
            .map(|known| known.path.clone())
            .ok_or_else(AppError::not_found)
    }

    /// For when the window is gone.
    pub fn forget_looked_at(&self) {
        lock(&self.downloads.looking).cancel();
        lock(&self.downloads.looked_at).clear();
        let _ = remove(&self.paths.looked_at());
    }

    /// Looks for a newer version every few days, next to the download that asks for it.
    fn refresh_old_tools(&self) {
        let note = self.paths.root.join("tools").join("checked");
        let changed = fs::metadata(&note).and_then(|note| note.modified()).ok();
        let age = changed.and_then(|changed| changed.elapsed().ok());
        // Without a note they were never fetched, which is a job of its own.
        if age.is_none_or(|age| age < TOOLS_AGE) || fs::write(&note, []).is_err() {
            return;
        }
        let handle = self.handle.clone();
        aside("tools", move || {
            app::with(&handle, |app| {
                let sources = app.sources();
                let install = sources.install_tools(|_| ());
                if let Err(error) = app.wait_for(install, &Cancel::default()) {
                    eprintln!("could not renew the tools: {error:?}");
                }
            })
        });
    }

    /// The tools are as new as they can be.
    pub fn note_new_tools(&self) {
        let folder = self.paths.root.join("tools");
        let _ = fs::create_dir_all(&folder).and_then(|()| fs::write(folder.join("checked"), []));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::TestFolder;

    #[test]
    fn a_download_never_replaces_another() {
        let folder = TestFolder::new();
        fs::write(folder.0.join("Title.mkv"), "first").unwrap();
        let path = {
            let desk = Desk::new(&folder.0).unwrap();
            fs::write(desk.0.join("Title.webm"), "half").unwrap();
            let whole = desk.0.join("Title.mkv");
            fs::write(&whole, "second").unwrap();
            desk.hand_over(&whole, &folder.0).unwrap()
        };
        assert_eq!(path, folder.0.join("Title (2).mkv"));
        assert_eq!(fs::read(path).unwrap(), b"second");
        assert_eq!(fs::read(folder.0.join("Title.mkv")).unwrap(), b"first");
        // The other half and the hidden folder are gone.
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 2);
    }

    /// What a page says about a hit must not make the window ask any other computer, such as one at home.
    #[test]
    fn the_window_only_loads_from_places_it_knows() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let rules = &config["app"]["security"]["csp"];
        let allows = |kind: &str, host: &str| {
            let rule = rules[kind].as_str().unwrap();
            assert!(!rule
                .split(' ')
                .any(|it| matches!(it, "https:" | "http:" | "*")));
            rule.split(' ')
                .filter_map(|it| it.strip_prefix("https://"))
                .any(|it| match it.strip_prefix('*') {
                    Some(end) => host.ends_with(end),
                    None => host == it,
                })
        };
        for host in [
            "i.ytimg.com",
            "ts2.mm.bing.net",
            "i.imgflip.com",
            "media.tenor.com",
            "api.openverse.org",
            "upload.wikimedia.org",
            "p16.tiktokcdn.com",
            "i1.sndcdn.com",
            "i.scdn.co",
            "resources.tidal.com",
        ] {
            assert!(allows("img-src", host), "{host}");
        }
        assert!(allows("media-src", "www.myinstants.com"));
        assert!(allows("media-src", "us-tuna-sounds-files.voicemod.net"));
        for host in [
            "router.local",
            "192.168.1.1",
            "example.com",
            "evilytimg.com",
        ] {
            assert!(
                !allows("img-src", host) && !allows("media-src", host),
                "{host}"
            );
        }
    }

    #[test]
    fn a_download_that_fails_leaves_nothing() {
        let folder = TestFolder::new();
        let desk = Desk::new(&folder.0).unwrap();
        assert!(desk.hand_over(&desk.0.join("none.mp4"), &folder.0).is_err());
        clear_desks(&folder.0);
        assert!(desk.0.exists(), "it is still being used");
        drop(desk);
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 0);
    }
}
