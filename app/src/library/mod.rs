//! The clips on this computer.
//!
//! The list is in memory only while the window is open. Everything else, such as adding a clip from the
//! tray, works on the file.

mod import;
mod index;
mod limit;
mod pictures;
pub mod probe;
mod scan;
mod sounds;
mod trash;

pub use index::Album;

use crate::{
    app::App,
    error::{AppError, Kind, Result},
    util::{aside, lock, now_ms, Id},
    window,
};
use index::{Entry, Index, Line};
use pictures::Pictures;
use serde::{Deserialize, Serialize};
use snapclutch_core::{Clip, Marker};
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
};

/// How many new files are read before the window hears of them.
const AT_ONCE: usize = 40;

pub struct Library {
    path: PathBuf,
    open: Mutex<Option<Index>>,
    /// Only one look at the folder at a time.
    scanning: Mutex<()>,
    /// What came in since the start. The clock may say something else about their age.
    fresh: Mutex<HashSet<Id>>,
    pub pictures: Pictures,
}

/// What the window may change. A field that is missing stays.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ClipChange {
    title: Option<String>,
    favorite: Option<bool>,
    albums: Option<Vec<Id>>,
    #[serde(deserialize_with = "present")]
    game: Option<Option<Id>>,
    markers: Option<Vec<Marker>>,
}

/// Tells `null` apart from a field that is missing.
fn present<'de, D: serde::Deserializer<'de>>(
    value: D,
) -> std::result::Result<Option<Option<Id>>, D::Error> {
    Option::deserialize(value).map(Some)
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct ClipNews {
    pub added: Vec<Clip>,
    pub changed: Vec<Clip>,
    pub removed: Vec<Id>,
}

/// Sizes in bytes.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Storage {
    clips_bytes: u64,
    trash_bytes: u64,
    cache_bytes: u64,
    free_bytes: u64,
    total_bytes: u64,
    folder: PathBuf,
    /// Whether clips can be saved there.
    writable: bool,
}

impl Library {
    pub fn new(folder: PathBuf) -> Self {
        Self {
            path: folder.join("clips.jsonl"),
            open: Mutex::default(),
            scanning: Mutex::default(),
            fresh: Mutex::default(),
            pictures: Pictures::default(),
        }
    }

    /// Looks at the list, which is read from the disk if it is not in memory. `keep` leaves it there.
    fn read<T>(&self, keep: bool, look: impl FnOnce(&mut Index) -> io::Result<T>) -> Result<T> {
        let mut open = lock(&self.open);
        let mut index = match open.take() {
            Some(index) => index,
            None => index::load(&self.path)?,
        };
        let result = look(&mut index);
        if keep {
            *open = Some(index);
        }
        Ok(result?)
    }

    /// Writes changes down and takes them over.
    fn change<T>(&self, keep: bool, change: impl FnOnce(&Index) -> (Vec<Line>, T)) -> Result<T> {
        self.read(keep, |index| {
            let (lines, result) = change(index);
            index::append(&self.path, &lines)?;
            lines.into_iter().for_each(|line| index.apply(line));
            Ok(result)
        })
    }

    /// Adds clips that were found and not made, unless somebody else has added their file meanwhile.
    fn add_found(&self, keep: bool, found: Vec<Entry>) -> Result<Vec<Clip>> {
        self.change(keep, |index| {
            let known: HashSet<PathBuf> = index.clips().map(|clip| scan::key(&clip.path)).collect();
            let is_new = |entry: &Entry| !known.contains(&scan::key(&entry.clip.path));
            let found: Vec<Entry> = found.into_iter().filter(is_new).collect();
            let lines = found.iter().map(Line::put).collect();
            (lines, found.into_iter().map(|entry| entry.clip).collect())
        })
    }

    /// Puts in a file that we made. If a look at the folder was faster, that clip becomes this one.
    fn adopt(&self, keep: bool, clip: &mut Clip) -> Result<bool> {
        self.change(keep, |index| {
            let key = scan::key(&clip.path);
            let known = index.clips().find(|known| scan::key(&known.path) == key);
            if let Some(known) = known {
                clip.id.clone_from(&known.id);
            }
            (vec![Line::put(&clip.clone().into())], known.is_some())
        })
    }

    /// Forgets the list until somebody needs it again.
    pub fn rest(&self) {
        lock(&self.open).take();
    }

    fn note_fresh<'a>(&self, clips: impl IntoIterator<Item = &'a Clip>) {
        let ids = clips.into_iter().map(|clip| clip.id.clone());
        lock(&self.fresh).extend(ids);
    }

    /// Only of a list that is in memory, because only the window wants to know.
    pub fn count_by_game(&self) -> HashMap<Id, usize> {
        let mut counts = HashMap::new();
        if let Some(index) = &*lock(&self.open) {
            for clip in index.clips().filter(|clip| clip.trashed.is_none()) {
                if let Some(game) = &clip.game {
                    *counts.entry(game.clone()).or_default() += 1;
                }
            }
        }
        counts
    }
}

impl App {
    fn keeps_library(&self) -> bool {
        window::is_open(&self.handle)
    }

    pub fn clip(&self, id: &str) -> Result<Clip> {
        let keep = self.keeps_library();
        let found = self
            .library
            .read(keep, |index| Ok(index.entries.get(id).cloned()))?;
        found
            .map(|entry| entry.clip)
            .ok_or_else(AppError::not_found)
    }

    pub fn all_clips(&self) -> Result<Vec<Clip>> {
        let keep = self.keeps_library();
        self.library
            .read(keep, |index| Ok(index.clips().cloned().collect()))
    }

    /// Everything, for a window that just opened.
    pub fn clips_and_albums(&self) -> Result<(Vec<Clip>, Vec<Album>)> {
        self.library.read(true, |index| {
            Ok((index.clips().cloned().collect(), index.albums.clone()))
        })
    }

    fn announce_clips(&self, news: ClipNews) {
        self.clips_moved(&news.changed);
        if !(news.added.is_empty() && news.changed.is_empty() && news.removed.is_empty()) {
            self.tell_window("clips", || news);
        }
    }

    /// Costs one line in a file, however large the library is.
    pub fn add_clip(&self, clip: Clip) -> Result<()> {
        self.add_clips(vec![clip])
    }

    /// Takes over a file that we made ourselves and that is in place already.
    pub fn adopt(&self, path: &Path, change: impl FnOnce(&mut Clip)) -> Result<Clip> {
        let mut clip = self.examine(path)?;
        change(&mut clip);
        let was_known = self.library.adopt(self.keeps_library(), &mut clip)?;
        self.library.note_fresh([&clip]);
        let mut news = ClipNews::default();
        if was_known {
            news.changed.push(clip.clone());
        } else {
            news.added.push(clip.clone());
        }
        self.announce_clips(news);
        if clip.game.is_some() {
            self.announce_games();
        }
        Ok(clip)
    }

    fn add_clips(&self, clips: Vec<Clip>) -> Result<()> {
        let lines: Vec<Line> = clips
            .iter()
            .map(|clip| Line::put(&clip.clone().into()))
            .collect();
        {
            let mut open = lock(&self.library.open);
            index::append(&self.library.path, &lines)?;
            if let Some(index) = &mut *open {
                lines.into_iter().for_each(|line| index.apply(line));
            }
        }
        self.library.note_fresh(&clips);
        let has_games = clips.iter().any(|clip| clip.game.is_some());
        self.announce_clips(ClipNews {
            added: clips,
            ..ClipNews::default()
        });
        if has_games {
            self.announce_games();
        }
        Ok(())
    }

    pub fn update_clip(&self, id: &str, change: ClipChange) -> Result<Clip> {
        let changed = self.library.change(self.keeps_library(), |index| {
            let Some(mut entry) = index.entries.get(id).cloned() else {
                return (Vec::new(), None);
            };
            let clip = &mut entry.clip;
            if let Some(title) = change.title {
                clip.title = title.trim().chars().take(200).collect();
            }
            if let Some(favorite) = change.favorite {
                clip.favorite = favorite;
            }
            if let Some(albums) = change.albums {
                clip.albums = albums;
            }
            if let Some(game) = change.game {
                clip.game = game;
            }
            if let Some(mut markers) = change.markers {
                markers.retain(|marker| marker.at.is_finite() && marker.at >= 0.0);
                markers.sort_by(|a, b| a.at.total_cmp(&b.at));
                clip.markers = markers;
            }
            (vec![Line::put(&entry)], Some(entry.clip))
        })?;
        let clip = changed.ok_or_else(AppError::not_found)?;
        self.announce_clips(ClipNews {
            changed: vec![clip.clone()],
            ..ClipNews::default()
        });
        self.announce_games();
        Ok(clip)
    }

    /// Notes that we wrote the file of a clip anew.
    pub fn renew_clip(&self, id: &str, change: impl FnOnce(&mut Clip)) -> Result<Clip> {
        let changed = self.library.change(self.keeps_library(), |index| {
            let Some(mut entry) = index.entries.get(id).cloned() else {
                return (Vec::new(), None);
            };
            change(&mut entry.clip);
            (vec![Line::put(&entry)], Some(entry.clip))
        })?;
        let clip = changed.ok_or_else(AppError::not_found)?;
        // They show what it was before.
        self.forget_pictures(id);
        self.announce_clips(ClipNews {
            changed: vec![clip.clone()],
            ..ClipNews::default()
        });
        Ok(clip)
    }

    pub fn set_albums(&self, albums: Vec<Album>) -> Result<()> {
        let changed = self.library.change(self.keeps_library(), |index| {
            let mut lines = vec![Line::Albums(albums.clone())];
            let mut changed = Vec::new();
            // Clips leave an album that is gone.
            for entry in index.entries.values() {
                let is_known = |id: &Id| albums.iter().any(|album| album.id == *id);
                if !entry.clip.albums.iter().all(is_known) {
                    let mut entry = entry.clone();
                    entry.clip.albums.retain(is_known);
                    lines.push(Line::put(&entry));
                    changed.push(entry.clip);
                }
            }
            (lines, changed)
        })?;
        self.announce_clips(ClipNews {
            changed,
            ..ClipNews::default()
        });
        Ok(())
    }

    /// The clips can still be restored.
    pub fn trash_clips(&self, ids: &[Id]) -> Result<()> {
        let root = self.clips_folder();
        let changed = self
            .library
            .trash(self.keeps_library(), ids, &root, now_ms())?;
        self.announce_moved(changed);
        Ok(())
    }

    /// One that cannot be put back stays in the trash, and the others still leave it.
    pub fn restore_clips(&self, ids: &[Id]) -> Result<()> {
        let (changed, failed) = self.library.restore(self.keeps_library(), ids)?;
        self.announce_moved(changed);
        failed.map_or(Ok(()), |error| Err(error.into()))
    }

    fn announce_moved(&self, changed: Vec<Clip>) {
        self.announce_clips(ClipNews {
            changed,
            ..ClipNews::default()
        });
        self.announce_games();
    }

    /// For good. A file that somebody still has open stays, and so does its clip.
    pub fn delete_clips(&self, ids: &[Id]) -> Result<()> {
        let (removed, failed) = self.library.delete(self.keeps_library(), ids)?;
        for id in &removed {
            self.forget_pictures(id);
            self.forget_image(id);
        }
        self.announce_clips(ClipNews {
            removed,
            ..ClipNews::default()
        });
        self.announce_games();
        failed.map_or(Ok(()), |error| Err(error.into()))
    }

    /// Whether some clip has this file already.
    pub fn knows_file(&self, path: &Path) -> Result<bool> {
        self.library.read(self.keeps_library(), |index| {
            Ok(index.clips().any(|clip| clip.path == path))
        })
    }

    /// Finds files that came or went while nobody looked. A moment later, on a thread of its own.
    pub fn scan_library_aside(&self) {
        let handle = self.handle.clone();
        aside("library", move || {
            crate::app::with(&handle, |app| {
                if let Err(error) = app.scan_library() {
                    eprintln!("could not look for new clips: {error:?}");
                }
            })
        });
    }

    fn scan_library(&self) -> Result<()> {
        let Ok(_one) = self.library.scanning.try_lock() else {
            return Ok(());
        };
        // Before the look at the folder, which would take it for a file from elsewhere.
        if let Err(error) = self.rescue_recording() {
            eprintln!("a recording waits to be rescued: {error:?}");
        }
        let folder = self.clips_folder();
        let Some(listing) = scan::look(&folder) else {
            return Ok(());
        };
        let is_busy = |path: &Path| self.recorder.is_unfinished(path);
        for half in scan::halves(&folder, is_busy) {
            if let Err(error) = fs::remove_file(&half) {
                eprintln!("an unfinished clip stays: {error}");
            }
        }
        let keep = self.keeps_library();
        let (news, new, stray) = self
            .library
            .settle(keep, listing, now_ms(), scan::is_gone)?;
        news.removed.iter().for_each(|id| self.forget_pictures(id));
        self.announce_clips(news);
        for files in new.chunks(AT_ONCE) {
            let is_ready = |file: &&scan::Found| !self.recorder.is_unfinished(&file.path);
            let clips = files.iter().filter(is_ready);
            let clips: Vec<Entry> = clips
                .filter_map(|file| self.take_stock(file))
                .map(Entry::from)
                .collect();
            self.add_found(clips)?;
        }
        // Better in the list of the trash than hidden for ever.
        let stray = stray.iter().filter_map(|file| {
            let mut clip = self.take_stock(file)?;
            clip.trashed = Some(now_ms());
            let home = Some(folder.join(file.path.file_name()?));
            Some(Entry { clip, home })
        });
        self.add_found(stray.collect())
    }

    fn add_found(&self, found: Vec<Entry>) -> Result<()> {
        if found.is_empty() {
            return Ok(());
        }
        let added = self.library.add_found(self.keeps_library(), found)?;
        let has_games = added.iter().any(|clip| clip.game.is_some());
        self.announce_clips(ClipNews {
            added,
            ..ClipNews::default()
        });
        if has_games {
            self.announce_games();
        }
        Ok(())
    }

    pub fn keep_storage_limit_aside(&self) {
        let handle = self.handle.clone();
        aside("storage", move || {
            crate::app::with(&handle, |app| {
                app.paths.clear_shared();
                if let Err(error) = app.keep_storage_limit() {
                    eprintln!("could not make room: {error:?}");
                }
            })
        });
    }

    /// Moves the oldest clips to the trash if there is a limit, and empties the trash of what has been
    /// there for long.
    pub fn keep_storage_limit(&self) -> Result<()> {
        // As the window shows it.
        let limit = u64::from(self.settings().storage_limit) << 30;
        let (keep, now) = (self.keeps_library(), now_ms());
        let is_sure = self.library.trusts_clock(now);
        let sizes = |index: &mut Index| {
            let has_trash = index.clips().any(|clip| clip.trashed.is_some());
            let bytes = index.clips().map(|clip| clip.bytes).sum::<u64>();
            Ok(has_trash || (limit > 0 && bytes > limit))
        };
        if !self.library.read(keep, sizes)? {
            return Ok(());
        }
        let used = self.clips_in_projects();
        let fresh = lock(&self.library.fresh).clone();
        let stays = |clip: &Clip| fresh.contains(&clip.id) || used.has(clip);
        let (old, outdated, undated) = self.library.read(keep, |index| {
            Ok((
                limit::too_much(index, limit, now, stays),
                limit::outdated(index, limit, now, stays),
                limit::undated(index),
            ))
        })?;
        if !old.is_empty() {
            self.trash_clips(&old)?;
        }
        if is_sure {
            self.library.date_trash(keep, &undated, now)?;
            if !outdated.is_empty() {
                self.delete_clips(&outdated)?;
            }
        }
        Ok(())
    }

    pub fn storage(&self) -> Result<Storage> {
        let folder = self.clips_folder();
        let (clips_bytes, trash_bytes) = self.library.read(self.keeps_library(), |index| {
            Ok(index.clips().fold((0, 0), |(here, trash), clip| {
                if clip.trashed.is_some() {
                    (here, trash + clip.bytes)
                } else {
                    (here + clip.bytes, trash)
                }
            }))
        })?;
        // The folder may not be there before the first clip.
        let disk = folder.ancestors().find(|folder| folder.is_dir());
        let writable = disk.is_some_and(|folder| crate::paths::try_writing(folder).is_ok());
        let (free_bytes, total_bytes) = disk.and_then(disk_space).unwrap_or((0, 0));
        Ok(Storage {
            clips_bytes,
            trash_bytes,
            cache_bytes: crate::paths::folder_size(&self.paths.cache()),
            free_bytes,
            total_bytes,
            folder,
            writable,
        })
    }

    /// Everything in the cache can be made again.
    pub fn clear_cache(&self) -> Result<()> {
        if self.jobs.is_busy() || self.editor.is_open() {
            return Err(Kind::Busy.into());
        }
        for file in fs::read_dir(self.paths.cache())
            .into_iter()
            .flatten()
            .flatten()
        {
            // What is being shown right now goes the next time.
            let _ = crate::paths::remove(&file.path());
        }
        Ok(())
    }

    /// Paths of clips, for the clipboard and for dragging.
    pub fn clip_paths(&self, ids: &[Id]) -> Result<Vec<PathBuf>> {
        let found: Vec<PathBuf> = self.library.read(self.keeps_library(), |index| {
            let clips = ids.iter().filter_map(|id| index.entries.get(id));
            Ok(clips.map(|entry| entry.clip.path.clone()).collect())
        })?;
        if found.is_empty() {
            Err(Kind::NotFound.into())
        } else {
            Ok(found)
        }
    }
}

/// Free and all bytes of the disk that a folder is on.
#[cfg(windows)]
fn disk_space(folder: &Path) -> Option<(u64, u64)> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let path: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    let (mut free, mut total) = (0, 0);
    let known =
        unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut free, &mut total, std::ptr::null_mut()) };
    (known != 0).then_some((free, total))
}

#[cfg(not(windows))]
fn disk_space(folder: &Path) -> Option<(u64, u64)> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(folder.as_os_str().as_bytes()).ok()?;
    let mut disk: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(path.as_ptr(), &mut disk) } != 0 {
        return None;
    }
    let block = disk.f_frsize as u64;
    Some((disk.f_bavail as u64 * block, disk.f_blocks as u64 * block))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::TestFolder;

    #[test]
    fn changes_from_the_window_tell_null_from_missing() {
        let read = |text| serde_json::from_str::<ClipChange>(text).unwrap();
        assert_eq!(read(r#"{"title":"a"}"#).game, None);
        assert_eq!(read(r#"{"game":null}"#).game, Some(None));
        assert_eq!(read(r#"{"game":"cs"}"#).game, Some(Some("cs".into())));
    }

    #[test]
    fn disks_have_space() {
        let (free, total) = disk_space(&std::env::temp_dir()).unwrap();
        assert!(0 < free && free <= total);
    }

    #[test]
    fn a_file_gets_only_one_clip() {
        let folder = TestFolder::new();
        let library = Library::new(folder.0.clone());
        let clip = |id: &str, title: &str| Clip {
            id: id.into(),
            title: title.into(),
            path: folder.0.join("a.mp4"),
            ..Clip::default()
        };
        // The look at the folder was faster than the export that made the file.
        let added = library.add_found(true, vec![clip("found", "a").into()]);
        assert_eq!(added.unwrap().len(), 1);
        let mut made = clip("made", "My edit");
        assert!(library.adopt(true, &mut made).unwrap());
        assert_eq!(made.id, "found");
        // Or slower.
        let added = library.add_found(true, vec![clip("again", "a").into()]);
        assert!(added.unwrap().is_empty());
        let clips = library.read(true, |index| Ok(index.clips().cloned().collect::<Vec<_>>()));
        assert_eq!(clips.unwrap(), [made]);
    }

    #[test]
    fn the_list_leaves_memory_when_nobody_needs_it() {
        let folder = TestFolder::new();
        let library = Library::new(folder.0.clone());
        let put = |id: &str| {
            let clip = Clip {
                id: id.into(),
                game: Some("g".into()),
                ..Clip::default()
            };
            Line::put(&clip.into())
        };
        library.change(false, |_| (vec![put("a")], ())).unwrap();
        assert!(library.count_by_game().is_empty());
        library.change(true, |_| (vec![put("b")], ())).unwrap();
        assert_eq!(library.count_by_game()["g"], 2);
        library.rest();
        assert!(library.count_by_game().is_empty());
    }
}
