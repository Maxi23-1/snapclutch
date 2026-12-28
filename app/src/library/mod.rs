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

pub use index::Album;

use crate::{
    app::App,
    error::{AppError, Kind, Result},
    names,
    util::{aside, lock, now_ms, Id},
    window,
};
use index::{Entry, Index, Line};
use pictures::Pictures;
use serde::{Deserialize, Serialize};
use snapclutch_core::{Clip, Marker};
use std::{
    collections::HashMap,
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

    /// Forgets the list until somebody needs it again.
    pub fn rest(&self) {
        lock(&self.open).take();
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

    /// Everything, for a window that just opened.
    pub fn clips_and_albums(&self) -> Result<(Vec<Clip>, Vec<Album>)> {
        self.library.read(true, |index| {
            Ok((index.clips().cloned().collect(), index.albums.clone()))
        })
    }

    fn announce_clips(&self, news: ClipNews) {
        if !(news.added.is_empty() && news.changed.is_empty() && news.removed.is_empty()) {
            self.tell_window("clips", || news);
        }
    }

    /// Costs one line in a file, however large the library is.
    pub fn add_clip(&self, clip: Clip) -> Result<()> {
        self.add_clips(vec![clip])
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
        let now = now_ms();
        self.move_clips(ids, |entry| {
            if entry.clip.trashed.is_some() {
                return false;
            }
            entry.clip.trashed = Some(now);
            // On another disk it only gets marked, because copying it takes too long.
            if entry.clip.path.starts_with(&root) {
                let ext = entry.clip.path.extension().unwrap_or_default().to_owned();
                let mut to = trash_folder(&root).join(&entry.clip.id);
                to.set_extension(ext);
                if fs::rename(&entry.clip.path, &to).is_ok() {
                    entry.home = Some(std::mem::replace(&mut entry.clip.path, to));
                }
            }
            true
        })
    }

    pub fn restore_clips(&self, ids: &[Id]) -> Result<()> {
        self.move_clips(ids, |entry| {
            if entry.clip.trashed.take().is_none() {
                return false;
            }
            if let Some(home) = entry.home.take() {
                if let Err(error) = go_home(&mut entry.clip.path, &home) {
                    eprintln!("could not put a clip back: {error}");
                    entry.home = Some(home);
                }
            }
            true
        })
    }

    /// `change` moves the file and says whether anything changed.
    fn move_clips(&self, ids: &[Id], change: impl Fn(&mut Entry) -> bool) -> Result<()> {
        let changed = self.library.change(self.keeps_library(), |index| {
            let mut entries: Vec<Entry> = ids
                .iter()
                .filter_map(|id| index.entries.get(id).cloned())
                .collect();
            entries.retain_mut(|entry| change(entry));
            let lines = entries.iter().map(Line::put).collect();
            (lines, entries.into_iter().map(|entry| entry.clip).collect())
        })?;
        self.announce_clips(ClipNews {
            changed,
            ..ClipNews::default()
        });
        self.announce_games();
        Ok(())
    }

    /// For good. A file that somebody still has open stays, and so does its clip.
    pub fn delete_clips(&self, ids: &[Id]) -> Result<()> {
        let (removed, failed) = self.library.change(self.keeps_library(), |index| {
            let mut removed = Vec::new();
            let mut failed = None;
            for id in ids {
                let Some(entry) = index.entries.get(id) else {
                    continue;
                };
                match fs::remove_file(&entry.clip.path) {
                    Err(error) if error.kind() != io::ErrorKind::NotFound => failed = Some(error),
                    _ => removed.push(id.clone()),
                }
            }
            let lines = removed.iter().cloned().map(Line::Drop).collect();
            (lines, (removed, failed))
        })?;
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
        let Some(files) = scan::list(&folder) else {
            return Ok(());
        };
        let keep = self.keeps_library();
        let changes = self.library.read(keep, |index| {
            // A disk that is not connected says nothing about its clips.
            let exists = |path: &Path| path.exists() || !path.ancestors().any(Path::is_dir);
            Ok(scan::compare(&folder, files, index, exists))
        })?;
        let news = self.library.change(keep, |index| {
            let mut news = ClipNews {
                removed: changes.gone,
                ..ClipNews::default()
            };
            let mut lines: Vec<Line> = news.removed.iter().cloned().map(Line::Drop).collect();
            for (id, path) in changes.moved {
                if let Some(entry) = index.entries.get(&id) {
                    let mut entry = entry.clone();
                    entry.clip.path = path;
                    lines.push(Line::put(&entry));
                    news.changed.push(entry.clip);
                }
            }
            (lines, news)
        })?;
        news.removed.iter().for_each(|id| self.forget_pictures(id));
        self.announce_clips(news);
        for files in changes.new.chunks(AT_ONCE) {
            let is_ready = |file: &&scan::Found| !self.recorder.is_unfinished(&file.path);
            let clips = files.iter().filter(is_ready);
            let clips: Vec<Clip> = clips.filter_map(|file| self.take_stock(file)).collect();
            if !clips.is_empty() {
                self.add_clips(clips)?;
            }
        }
        Ok(())
    }

    pub fn keep_storage_limit_aside(&self) {
        let handle = self.handle.clone();
        aside("storage", move || {
            crate::app::with(&handle, |app| {
                if let Err(error) = app.keep_storage_limit() {
                    eprintln!("could not make room: {error:?}");
                }
            })
        });
    }

    /// Moves the oldest clips to the trash if there is a limit, and empties the trash of what has been
    /// there for long.
    pub fn keep_storage_limit(&self) -> Result<()> {
        let limit = u64::from(self.settings().storage_limit) * 1_000_000_000;
        let keep = self.keeps_library();
        let (old, outdated) = self.library.read(keep, |index| {
            Ok((
                limit::too_much(index, limit),
                limit::outdated(index, limit, now_ms()),
            ))
        })?;
        if !old.is_empty() {
            self.trash_clips(&old)?;
        }
        if !outdated.is_empty() {
            self.delete_clips(&outdated)?;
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
            return Err(AppError::other("something still needs it"));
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

fn trash_folder(root: &Path) -> PathBuf {
    let folder = root.join(scan::TRASH);
    if !folder.exists() && fs::create_dir_all(&folder).is_ok() {
        #[cfg(windows)]
        hide(&folder);
    }
    folder
}

#[cfg(windows)]
fn hide(folder: &Path) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{SetFileAttributesW, FILE_ATTRIBUTE_HIDDEN};
    let path: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    unsafe { SetFileAttributesW(path.as_ptr(), FILE_ATTRIBUTE_HIDDEN) };
}

fn go_home(path: &mut PathBuf, home: &Path) -> io::Result<()> {
    let folder = home.parent().unwrap_or(Path::new(""));
    fs::create_dir_all(folder)?;
    let stem = home.file_stem().unwrap_or_default().to_string_lossy();
    let ext = home.extension().unwrap_or_default().to_string_lossy();
    let free = names::free_path(folder, &stem, &ext, Path::exists);
    fs::rename(&path, &free)?;
    *path = free;
    Ok(())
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
    fn restored_files_never_replace_others() {
        let folder = TestFolder::new();
        let home = folder.0.join("Portal 2").join("a.mp4");
        let mut path = folder.0.join("id.mp4");
        fs::write(&path, "clip").unwrap();
        fs::create_dir_all(home.parent().unwrap()).unwrap();
        fs::write(&home, "other").unwrap();
        go_home(&mut path, &home).unwrap();
        assert_eq!(path, folder.0.join("Portal 2").join("a (2).mp4"));
        assert_eq!(fs::read(&home).unwrap(), b"other");
    }

    #[test]
    fn disks_have_space() {
        let (free, total) = disk_space(&std::env::temp_dir()).unwrap();
        assert!(0 < free && free <= total);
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
