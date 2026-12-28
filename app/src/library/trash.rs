//! Moves clips to the trash, back, and away for good.
//!
//! The file moves first and the list follows. If the list cannot be written, the file goes back. If the computer
//! stops in between, the next look at the folder finds the file and corrects the list.

use super::{
    index::{self, Entry, Index, Line},
    limit::Watch,
    scan::{self, Found, Listing},
    ClipNews, Library,
};
use crate::{error::Result, names, store, util::Id};
use snapclutch_core::Clip;
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
};

/// Clips that changed, and the last thing that went wrong with the others.
type Moved = (Vec<Clip>, Option<io::Error>);

impl Library {
    pub(super) fn trash(&self, keep: bool, ids: &[Id], root: &Path, now: u64) -> Result<Vec<Clip>> {
        let (moved, _) = self.move_clips(keep, ids, |entry, is_shared| {
            if entry.clip.trashed.is_some() {
                return Ok(false);
            }
            entry.clip.trashed = Some(now);
            // On another disk it only gets marked, because copying it takes too long. A file that another clip
            // has too is not ours to move.
            if entry.clip.path.starts_with(root) && !is_shared {
                let ext = entry.clip.path.extension().unwrap_or_default().to_owned();
                let mut to = trash_folder(root).join(&entry.clip.id);
                to.set_extension(ext);
                if !to.exists() && fs::rename(&entry.clip.path, &to).is_ok() {
                    entry.home = Some(std::mem::replace(&mut entry.clip.path, to));
                }
            }
            Ok(true)
        })?;
        Ok(moved)
    }

    pub(super) fn restore(&self, keep: bool, ids: &[Id]) -> Result<Moved> {
        self.move_clips(keep, ids, |entry, _| {
            if entry.clip.trashed.is_none() {
                return Ok(false);
            }
            if let Some(home) = &entry.home {
                go_home(&mut entry.clip.path, home)?;
            }
            (entry.clip.trashed, entry.home) = (None, None);
            Ok(true)
        })
    }

    /// `change` moves the file and says whether anything changed. It also learns whether another clip has the
    /// same file.
    fn move_clips(
        &self,
        keep: bool,
        ids: &[Id],
        change: impl Fn(&mut Entry, bool) -> io::Result<bool>,
    ) -> Result<Moved> {
        self.read(keep, |index| {
            let mut moved: Vec<(PathBuf, Entry)> = Vec::new();
            let mut failed = None;
            for id in ids {
                let Some(mut entry) = index.entries.get(id).cloned() else {
                    continue;
                };
                let before = entry.clip.path.clone();
                let is_shared = shares_file(index, &entry.clip, &HashSet::new());
                match change(&mut entry, is_shared) {
                    Ok(true) => moved.push((before, entry)),
                    Ok(false) => {}
                    Err(error) => failed = Some(error),
                }
            }
            let lines: Vec<Line> = moved.iter().map(|(_, entry)| Line::put(entry)).collect();
            if let Err(error) = index::append(&self.path, &lines) {
                for (before, entry) in moved.iter().rev() {
                    if *before != entry.clip.path {
                        // If even this fails, the next look at the folder finds it.
                        let _ = fs::rename(&entry.clip.path, before);
                    }
                }
                return Err(error);
            }
            lines.into_iter().for_each(|line| index.apply(line));
            Ok((
                moved.into_iter().map(|(_, entry)| entry.clip).collect(),
                failed,
            ))
        })
    }

    pub(super) fn delete(&self, keep: bool, ids: &[Id]) -> Result<(Vec<Id>, Option<io::Error>)> {
        self.change(keep, |index| {
            let mut removed: HashSet<Id> = HashSet::new();
            let mut failed = None;
            for id in ids {
                let Some(entry) = index.entries.get(id) else {
                    continue;
                };
                let path = &entry.clip.path;
                if !shares_file(index, &entry.clip, &removed) {
                    match fs::remove_file(path) {
                        // On a disk that is not connected it would come back, and nobody would know it.
                        Err(error) if !scan::is_gone(path) => {
                            failed = Some(error);
                            continue;
                        }
                        _ => {}
                    }
                }
                removed.insert(id.clone());
            }
            let removed: Vec<Id> = removed.into_iter().collect();
            let lines = removed.iter().cloned().map(Line::Drop).collect();
            (lines, (removed, failed))
        })
    }

    /// Brings the list in line with the folder. Answers with files that no clip has: new ones, and some in the
    /// trash.
    pub(super) fn settle(
        &self,
        keep: bool,
        listing: Listing,
        now: u64,
        is_gone: impl Fn(&Path) -> bool,
    ) -> Result<(ClipNews, Vec<Found>, Vec<Found>)> {
        self.change(keep, |index| {
            let changes = scan::compare(listing, index, is_gone);
            let mut news = ClipNews {
                removed: changes.gone,
                ..ClipNews::default()
            };
            news.removed.extend(scan::doubles(index));
            news.removed.sort();
            news.removed.dedup();
            let mut lines: Vec<Line> = news.removed.iter().cloned().map(Line::Drop).collect();
            let mut put = |id: &Id, change: &dyn Fn(&mut Entry)| {
                if let Some(mut entry) = index.entries.get(id).cloned() {
                    change(&mut entry);
                    lines.push(Line::put(&entry));
                    news.changed.push(entry.clip);
                }
            };
            for (id, path) in &changes.moved {
                // Back in the folder, so it is not deleted any more, whoever brought it there.
                put(id, &|entry| {
                    entry.clip.path.clone_from(path);
                    (entry.clip.trashed, entry.home) = (None, None);
                });
            }
            for (id, path) in &changes.trashed {
                put(id, &|entry| {
                    let old = std::mem::replace(&mut entry.clip.path, path.clone());
                    entry.home.get_or_insert(old);
                    entry.clip.trashed.get_or_insert(now);
                });
            }
            (lines, (news, changes.new, changes.stray))
        })
    }

    /// Whether the clock can be believed enough to delete something because it is old.
    pub(super) fn trusts_clock(&self, now: u64) -> bool {
        let file = self.path.with_file_name("clock.json");
        let mut watch: Watch = store::find(&file).unwrap_or_default();
        let is_sure = watch.trusts(now);
        // Without the note it would be believed too early or too late the next time.
        store::save(&file, &watch).is_ok() && is_sure
    }

    /// Lets the time of these clips in the trash begin now.
    pub(super) fn date_trash(&self, keep: bool, ids: &[Id], now: u64) -> Result<()> {
        if ids.is_empty() {
            return Ok(());
        }
        self.change(keep, |index| {
            let entries = ids.iter().filter_map(|id| index.entries.get(id).cloned());
            let lines = entries.map(|mut entry| {
                entry.clip.trashed = Some(now);
                Line::put(&entry)
            });
            (lines.collect(), ())
        })
    }
}

/// Whether another clip has the same file, apart from those that are `gone`.
fn shares_file(index: &Index, clip: &Clip, gone: &HashSet<Id>) -> bool {
    let key = scan::key(&clip.path);
    index.clips().any(|other| {
        other.id != clip.id && !gone.contains(&other.id) && scan::key(&other.path) == key
    })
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::TestFolder;

    /// A folder with clips, and a library that knows them.
    struct Place {
        folder: TestFolder,
        library: Library,
    }

    impl Place {
        fn new(clips: &[&str]) -> Self {
            let folder = TestFolder::new();
            let root = folder.0.join("clips");
            fs::create_dir_all(&root).unwrap();
            let library = Library::new(folder.0.join("library"));
            let place = Self { folder, library };
            let lines = clips.iter().map(|id| {
                let path = place.root().join(format!("{id} clip.mp4"));
                fs::write(&path, format!("{id}'s pictures")).unwrap();
                let clip = Clip {
                    id: (*id).into(),
                    title: format!("Title of {id}"),
                    bytes: fs::metadata(&path).unwrap().len(),
                    path,
                    ..Clip::default()
                };
                Line::put(&clip.into())
            });
            let lines = lines.collect();
            place.library.change(true, |_| (lines, ())).unwrap();
            place
        }

        fn root(&self) -> PathBuf {
            self.folder.0.join("clips")
        }

        fn trash(&self, id: &str) -> Result<Vec<Clip>> {
            self.library.trash(true, &[id.into()], &self.root(), 77)
        }

        fn entry(&self, id: &str) -> Option<Entry> {
            let find = |index: &mut Index| Ok(index.entries.get(id).cloned());
            self.library.read(true, find).unwrap()
        }

        /// As after the next start.
        fn settle(&self) -> (ClipNews, Vec<Found>, Vec<Found>) {
            self.library.rest();
            let listing = scan::look(&self.root()).unwrap();
            self.library
                .settle(true, listing, 99, scan::is_gone)
                .unwrap()
        }

        /// Nothing can be written into the list, as on a full disk.
        fn jam(&self) -> PathBuf {
            let aside = self.folder.0.join("aside");
            fs::rename(&self.library.path, &aside).unwrap();
            fs::create_dir(&self.library.path).unwrap();
            aside
        }

        fn free(&self, aside: PathBuf) {
            fs::remove_dir(&self.library.path).unwrap();
            fs::rename(aside, &self.library.path).unwrap();
        }
    }

    #[test]
    fn clips_go_to_the_trash_and_come_back() {
        let place = Place::new(&["a"]);
        place.trash("a").unwrap();
        let entry = place.entry("a").unwrap();
        assert_eq!(entry.clip.trashed, Some(77));
        assert_eq!(entry.clip.path, place.root().join(".trash").join("a.mp4"));
        assert!(entry.clip.path.exists());
        let (changed, failed) = place.library.restore(true, &["a".into()]).unwrap();
        assert!(failed.is_none());
        assert_eq!(changed[0].path, place.root().join("a clip.mp4"));
        assert!(changed[0].path.exists() && changed[0].trashed.is_none());
        assert_eq!(place.entry("a").unwrap().home, None);
    }

    #[test]
    fn a_full_disk_moves_nothing() {
        let place = Place::new(&["a", "b"]);
        place.trash("b").unwrap();
        let aside = place.jam();
        assert!(place.trash("a").is_err());
        assert!(place.library.restore(true, &["b".into()]).is_err());
        place.free(aside);
        for id in ["a", "b"] {
            assert!(place.entry(id).unwrap().clip.path.exists());
        }
        assert_eq!(place.entry("a").unwrap().clip.trashed, None);
        assert_eq!(place.entry("b").unwrap().clip.trashed, Some(77));
        let (news, new, stray) = place.settle();
        assert!(news.changed.is_empty() && news.removed.is_empty());
        assert!(new.is_empty() && stray.is_empty());
    }

    #[test]
    fn a_crash_before_the_list_was_written_costs_nothing() {
        let place = Place::new(&["a", "b"]);
        place.trash("b").unwrap();
        // The files moved, and then the power was gone.
        let root = place.root();
        fs::rename(root.join("a clip.mp4"), root.join(".trash").join("a.mp4")).unwrap();
        fs::rename(root.join(".trash").join("b.mp4"), root.join("b clip.mp4")).unwrap();
        let (news, new, stray) = place.settle();
        assert!(news.removed.is_empty() && new.is_empty() && stray.is_empty());
        let (a, b) = (place.entry("a").unwrap(), place.entry("b").unwrap());
        assert_eq!(
            (a.clip.trashed, a.home),
            (Some(99), Some(root.join("a clip.mp4")))
        );
        assert_eq!((b.clip.trashed, b.home), (None, None));
        assert!(a.clip.path.exists() && b.clip.path.exists());
        assert_eq!(b.clip.title, "Title of b");
    }

    #[test]
    fn what_cannot_go_back_stays_in_the_trash() {
        let place = Place::new(&["a", "b"]);
        place.trash("a").unwrap();
        place.trash("b").unwrap();
        // Where it was is no folder any more.
        let mut entry = place.entry("a").unwrap();
        let file = place.root().join("in the way");
        fs::write(&file, "x").unwrap();
        entry.home = Some(file.join("a clip.mp4"));
        let lines = vec![Line::put(&entry)];
        place.library.change(true, |_| (lines, ())).unwrap();
        let ids = ["a".into(), "b".into()];
        let (changed, failed) = place.library.restore(true, &ids).unwrap();
        assert!(failed.is_some());
        assert_eq!(changed.len(), 1);
        let entry = place.entry("a").unwrap();
        assert!(entry.clip.trashed.is_some() && entry.clip.path.exists());
        assert!(place.entry("b").unwrap().clip.trashed.is_none());
        // And it is still known after the next look.
        assert!(place.settle().0.removed.is_empty());
    }

    #[test]
    fn the_last_clip_of_a_file_deletes_it() {
        let place = Place::new(&["a"]);
        let mut twin = place.entry("a").unwrap();
        twin.clip.id = "twin".into();
        let path = twin.clip.path.clone();
        if cfg!(windows) {
            // The same file for Windows.
            twin.clip.path = path.to_string_lossy().to_uppercase().into();
        }
        let lines = vec![Line::put(&twin)];
        place.library.change(true, |_| (lines, ())).unwrap();
        place.trash("twin").unwrap();
        assert!(path.exists());
        let (removed, failed) = place.library.delete(true, &["twin".into()]).unwrap();
        assert!(removed == ["twin"] && failed.is_none());
        assert!(path.exists());
        place.library.delete(true, &["a".into()]).unwrap();
        assert!(!path.exists() && place.entry("a").is_none());
    }

    #[test]
    fn strays_in_the_trash_are_found() {
        let place = Place::new(&[]);
        let trash = trash_folder(&place.root());
        fs::write(trash.join("old.mp4"), "x").unwrap();
        fs::write(place.root().join("new.mp4"), "x").unwrap();
        let (_, new, stray) = place.settle();
        assert_eq!(new[0].path, place.root().join("new.mp4"));
        assert_eq!(stray[0].path, trash.join("old.mp4"));
    }

    #[cfg(windows)]
    #[test]
    fn clips_on_a_missing_disk_are_not_forgotten() {
        let missing = |disk: &char| !Path::new(&format!("{disk}:\\")).exists();
        let Some(disk) = ('D'..='Z').find(missing) else {
            return;
        };
        let place = Place::new(&["a"]);
        let mut entry = place.entry("a").unwrap();
        entry.clip.path = format!("{disk}:\\clips\\.trash\\a.mp4").into();
        entry.clip.trashed = Some(1);
        let lines = vec![Line::put(&entry)];
        place.library.change(true, |_| (lines, ())).unwrap();
        let (removed, failed) = place.library.delete(true, &["a".into()]).unwrap();
        assert!(removed.is_empty() && failed.is_some());
        assert!(place.settle().0.removed.is_empty());
        assert!(place.entry("a").is_some());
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
}
