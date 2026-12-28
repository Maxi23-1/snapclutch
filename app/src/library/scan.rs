//! Compares the folder of the clips with the library, because people move files too.

use super::index::Index;
use crate::util::Id;
use snapclutch_core::{Clip, ClipKind};
use std::{
    collections::HashSet,
    fs::{self, File, Metadata},
    io::Read,
    path::{Path, PathBuf},
    time::{Duration, UNIX_EPOCH},
};

const VIDEOS: [&str; 6] = ["mp4", "mov", "m4v", "mkv", "webm", "avi"];
const PICTURES: [&str; 4] = ["png", "jpg", "jpeg", "webp"];
/// Folders in folders. Clips are one or two deep.
const DEEPEST: usize = 4;
/// Where deleted clips wait, in the folder of the clips.
pub const TRASH: &str = ".trash";

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub path: PathBuf,
    pub bytes: u64,
    /// Milliseconds since 1970.
    pub changed: u64,
}

/// What a folder of clips holds.
#[derive(Debug, Default)]
pub struct Listing {
    pub files: Vec<Found>,
    /// Those in the trash. They are called by the id of their clip.
    pub trash: Vec<Found>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Changes {
    pub gone: Vec<Id>,
    pub moved: Vec<(Id, PathBuf)>,
    /// They are in the trash, but the library did not get to write that down.
    pub trashed: Vec<(Id, PathBuf)>,
    pub new: Vec<Found>,
    /// In the trash, of no clip that is known.
    pub stray: Vec<Found>,
}

fn extension(path: &Path) -> String {
    let extension = path.extension().unwrap_or_default();
    extension.to_string_lossy().to_lowercase()
}

pub fn is_picture(path: &Path) -> bool {
    PICTURES.contains(&extension(path).as_str())
}

pub fn is_clip(path: &Path) -> bool {
    VIDEOS.contains(&extension(path).as_str()) || is_picture(path)
}

/// Every video and picture in a folder. `None` if it cannot be read, such as one on a disk that is not
/// connected. That says nothing about the clips on it.
pub fn list(folder: &Path) -> Option<Vec<Found>> {
    let mut found = Vec::new();
    let is_there = walk(folder, DEEPEST, &mut |path, data| {
        if is_clip(&path) && data.len() > 0 {
            found.push(describe(path, data));
        }
    });
    is_there.then_some(found)
}

pub fn look(folder: &Path) -> Option<Listing> {
    let files = list(folder)?;
    let trash = list(&folder.join(TRASH)).unwrap_or_default();
    Some(Listing { files, trash })
}

fn describe(path: PathBuf, data: &Metadata) -> Found {
    let changed = data.modified().ok();
    let changed = changed.and_then(|time| time.duration_since(UNIX_EPOCH).ok());
    Found {
        path,
        bytes: data.len(),
        changed: changed.map_or(0, |time| time.as_millis() as u64),
    }
}

/// Calls `each` for every file, but not for those in hidden folders, of which one is the trash.
fn walk(folder: &Path, depth: usize, each: &mut impl FnMut(PathBuf, &Metadata)) -> bool {
    let Ok(entries) = fs::read_dir(folder) else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Ok(data) = entry.metadata() else {
            continue;
        };
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let path = entry.path();
        if data.is_dir() {
            if depth > 0 {
                walk(&path, depth - 1, each);
            }
        } else {
            each(path, &data);
        }
    }
    true
}

/// Clips that were never finished, because the computer or the app ended while they were written.
/// `is_busy` knows those that are being written now.
pub fn halves(folder: &Path, is_busy: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
    const OLD: Duration = Duration::from_secs(24 * 60 * 60);
    let mut halves = Vec::new();
    walk(folder, DEEPEST, &mut |path, data| {
        let is_old = data
            .modified()
            .is_ok_and(|time| time.elapsed().is_ok_and(|age| age > OLD));
        let is_half = extension(&path) == "part" && is_old;
        if is_half && !is_busy(&path.with_extension("")) && is_ours(&path) {
            halves.push(path);
        }
    });
    halves
}

/// Browsers call their downloads the same. Only the recorder begins a file like this.
fn is_ours(path: &Path) -> bool {
    const START: &[u8] = b"ftypisom\0\0\x02\0isomiso2iso6mp41";
    let mut start = [0; 4 + START.len()];
    let read = File::open(path).and_then(|mut file| file.read_exact(&mut start));
    read.is_ok() && start.ends_with(START)
}

/// Whether the disk of a file is connected. If not, nobody knows if the file is still there.
pub fn is_connected(path: &Path) -> bool {
    let Some(nearest) = path.ancestors().skip(1).find(|folder| folder.is_dir()) else {
        return false;
    };
    // Windows takes the whole disk away. Elsewhere the place where it was may stay, with nothing in it.
    let places = ["/", "/media", "/run/media", "/mnt", "/Volumes"];
    let is_place = |folder: &Path| places.iter().any(|place| folder == Path::new(place));
    let is_empty = || fs::read_dir(nearest).is_ok_and(|mut files| files.next().is_none());
    cfg!(windows) || !(is_place(nearest) || nearest.parent().is_some_and(is_place) && is_empty())
}

/// Whether a file is really gone. One that cannot be looked at may still be there.
pub fn is_gone(path: &Path) -> bool {
    matches!(path.try_exists(), Ok(false)) && is_connected(path)
}

/// The same for every way to write a path that means the same file.
pub fn key(path: &Path) -> PathBuf {
    if cfg!(windows) {
        path.to_string_lossy().to_lowercase().into()
    } else {
        path.to_owned()
    }
}

/// The name without the number that it gets if another file has it already.
fn plain_stem(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let number = stem.rsplit_once(" (").and_then(|(name, rest)| {
        let digits = rest.strip_suffix(')')?;
        (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())).then_some(name)
    });
    number.unwrap_or(&stem).to_owned()
}

/// Finds out what became of the clips. `folder` was listed a moment ago, so only `is_gone` decides about a file
/// that is not on the list.
pub fn compare(listing: Listing, index: &Index, is_gone: impl Fn(&Path) -> bool) -> Changes {
    let mut changes = Changes::default();
    let known: HashSet<PathBuf> = index.clips().map(|clip| key(&clip.path)).collect();
    let is_new = |file: &Found| !known.contains(&key(&file.path));
    let there: HashSet<PathBuf> = listing.files.iter().map(|it| key(&it.path)).collect();
    let mut files: Vec<Found> = listing.files.into_iter().filter(is_new).collect();
    let mut trash: Vec<Found> = listing.trash.into_iter().filter(is_new).collect();
    for entry in index.entries.values() {
        let clip = &entry.clip;
        if there.contains(&key(&clip.path)) || !is_gone(&clip.path) {
            continue;
        }
        let is_it = |file: &Found| {
            let is_named = |path: &Path| {
                file.path.file_name() == path.file_name()
                    || plain_stem(&file.path) == plain_stem(path)
            };
            file.bytes == clip.bytes
                && (file.path.file_name() == clip.path.file_name()
                    || entry.home.as_deref().is_some_and(is_named))
        };
        let own = |file: &Found| file.path.file_stem() == Some(clip.id.as_ref());
        if let Some(at) = trash.iter().position(own) {
            changes
                .trashed
                .push((clip.id.clone(), trash.swap_remove(at).path));
        } else if let Some(at) = files.iter().position(is_it) {
            changes.moved.push((clip.id.clone(), files.remove(at).path));
        } else {
            changes.gone.push(clip.id.clone());
        }
    }
    (changes.new, changes.stray) = (files, trash);
    changes
}

/// Clips whose file another clip has too. The one that says most about it stays.
pub fn doubles(index: &Index) -> Vec<Id> {
    let mut clips: Vec<&Clip> = index.clips().collect();
    clips.sort_by_key(|clip| {
        let is_found = clip.kind == ClipKind::Imported;
        (
            clip.trashed.is_some(),
            is_found,
            !clip.favorite,
            clip.created,
            &clip.id,
        )
    });
    let mut known = HashSet::new();
    clips.retain(|clip| !known.insert(key(&clip.path)));
    clips.into_iter().map(|clip| clip.id.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{library::index::Line, util::TestFolder};
    use snapclutch_core::Clip;

    fn index(clips: &[(&str, &str, u64)]) -> Index {
        let mut index = Index::default();
        for (id, path, bytes) in clips {
            let clip = Clip {
                id: (*id).into(),
                path: path.into(),
                bytes: *bytes,
                ..Clip::default()
            };
            index.apply(Line::put(&clip.into()));
        }
        index
    }

    fn file(path: &str, bytes: u64) -> Found {
        Found {
            path: path.into(),
            bytes,
            changed: 0,
        }
    }

    #[test]
    fn differences_are_found() {
        let index = index(&[
            ("same", "clips/a.mp4", 1),
            ("moved", "clips/b.mp4", 2),
            ("gone", "clips/c.mp4", 3),
            ("elsewhere", "other/d.mp4", 4),
            // Made while the folder was being listed.
            ("later", "clips/e.mp4", 5),
        ]);
        let files = vec![
            file("clips/a.mp4", 1),
            file("clips/best/b.mp4", 2),
            // The same name, but not the same file.
            file("clips/best/c.mp4", 9),
        ];
        let trash = vec![file("clips/.trash/x.mp4", 7)];
        let there = [Path::new("other/d.mp4"), Path::new("clips/e.mp4")];
        let listing = Listing { files, trash };
        let changes = compare(listing, &index, |path| !there.contains(&path));
        assert_eq!(changes.gone, ["gone"]);
        assert_eq!(changes.moved, [("moved".into(), "clips/best/b.mp4".into())]);
        assert_eq!(changes.new, [file("clips/best/c.mp4", 9)]);
        assert_eq!(changes.stray, [file("clips/.trash/x.mp4", 7)]);
        assert!(changes.trashed.is_empty());
    }

    #[test]
    fn a_crash_on_the_way_to_the_trash_or_back_is_noticed() {
        let mut index = index(&[
            ("in", "clips/a.mp4", 1),
            ("out", "clips/.trash/out.mp4", 2),
            ("renamed", "clips/.trash/renamed.mp4", 3),
        ]);
        for (id, home) in [("out", "clips/b.mp4"), ("renamed", "clips/c.mp4")] {
            let entry = index.entries.get_mut(id).unwrap();
            entry.clip.trashed = Some(1);
            entry.home = Some(home.into());
        }
        let listing = Listing {
            files: vec![file("clips/b.mp4", 2), file("clips/c (2).mp4", 3)],
            trash: vec![file("clips/.trash/in.mp4", 1)],
        };
        let mut changes = compare(listing, &index, |_| true);
        changes.moved.sort();
        assert_eq!(
            changes.trashed,
            [("in".into(), "clips/.trash/in.mp4".into())]
        );
        assert_eq!(
            changes.moved,
            [
                ("out".into(), "clips/b.mp4".into()),
                ("renamed".into(), "clips/c (2).mp4".into())
            ]
        );
        assert!(changes.gone.is_empty() && changes.new.is_empty() && changes.stray.is_empty());
    }

    #[test]
    fn a_file_has_one_clip() {
        let mut index = index(&[
            ("found", "a.mp4", 1),
            ("saved", "a.mp4", 1),
            ("b", "b.mp4", 1),
        ]);
        index.entries.get_mut("found").unwrap().clip.kind = ClipKind::Imported;
        index.entries.get_mut("saved").unwrap().clip.kind = ClipKind::Replay;
        assert_eq!(doubles(&index), ["found"]);
    }

    #[test]
    fn only_old_halves_of_the_recorder_go() {
        let folder = TestFolder::new();
        let ours = b"\0\0\0\x24ftypisom\0\0\x02\0isomiso2iso6mp41avc1 and more";
        let make = |name: &str, bytes: &[u8], days: u64| {
            let path = folder.0.join(name);
            fs::write(&path, bytes).unwrap();
            let file = File::options().write(true).open(&path).unwrap();
            let time = std::time::SystemTime::now() - Duration::from_secs(days * 86_400 + 60);
            file.set_modified(time).unwrap();
            path
        };
        let old = make("old.mp4.part", ours, 1);
        let busy = make("busy.mp4.part", ours, 1);
        make("new.mp4.part", ours, 0);
        make(
            "download.mp4.part",
            b"\0\0\0\x20ftypisom\0\0\x02\0isomiso2avc1mp41",
            9,
        );
        make("whole.mp4", ours, 9);
        let halves = halves(&folder.0, |path| path == busy.with_extension(""));
        assert_eq!(halves, [old]);
    }

    #[test]
    fn a_missing_disk_is_not_a_missing_file() {
        let folder = TestFolder::new();
        assert!(is_gone(&folder.0.join("a.mp4")));
        assert!(is_gone(&folder.0.join("b").join("a.mp4")));
        #[cfg(windows)]
        if let Some(disk) = ('D'..='Z').find(|disk| !Path::new(&format!("{disk}:\\")).exists()) {
            assert!(!is_gone(Path::new(&format!("{disk}:\\clips\\a.mp4"))));
        }
        #[cfg(not(windows))]
        assert!(!is_gone(Path::new("/media/nobody/disk/a.mp4")));
    }

    #[test]
    fn only_videos_and_pictures_count() {
        let folder = TestFolder::new();
        let game = folder.0.join("Portal 2");
        let trash = folder.0.join(TRASH);
        for folder in [&game, &trash] {
            fs::create_dir_all(folder).unwrap();
        }
        for path in [
            game.join("a.MP4"),
            game.join("notes.txt"),
            folder.0.join("b.png"),
            trash.join("c.mp4"),
        ] {
            fs::write(path, "x").unwrap();
        }
        fs::write(folder.0.join("empty.mp4"), "").unwrap();
        let mut found: Vec<_> = list(&folder.0)
            .unwrap()
            .into_iter()
            .map(|file| file.path)
            .collect();
        found.sort();
        assert_eq!(found, [game.join("a.MP4"), folder.0.join("b.png")]);
        assert_eq!(list(&folder.0.join("missing")), None);
    }
}
