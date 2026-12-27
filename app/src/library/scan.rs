//! Compares the folder of the clips with the library, because people move files too.

use super::index::Index;
use crate::util::Id;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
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

#[derive(Debug, Default, PartialEq)]
pub struct Changes {
    pub gone: Vec<Id>,
    pub moved: Vec<(Id, PathBuf)>,
    pub new: Vec<Found>,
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
    collect(folder, DEEPEST, &mut found).then_some(found)
}

fn collect(folder: &Path, depth: usize, found: &mut Vec<Found>) -> bool {
    let Ok(entries) = fs::read_dir(folder) else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Ok(data) = entry.metadata() else {
            continue;
        };
        // Hidden folders are none of our business, and one is the trash.
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let path = entry.path();
        if data.is_dir() {
            if depth > 0 {
                collect(&path, depth - 1, found);
            }
        } else if is_clip(&path) && data.len() > 0 {
            let changed = data.modified().ok();
            let changed = changed.and_then(|time| time.duration_since(UNIX_EPOCH).ok());
            found.push(Found {
                path,
                bytes: data.len(),
                changed: changed.map_or(0, |time| time.as_millis() as u64),
            });
        }
    }
    true
}

/// `folder` was listed as `files`. Clips outside of it are looked up one by one with `exists`.
pub fn compare(
    folder: &Path,
    files: Vec<Found>,
    index: &Index,
    exists: impl Fn(&Path) -> bool,
) -> Changes {
    let mut changes = Changes::default();
    let there: HashSet<&Path> = files.iter().map(|file| file.path.as_path()).collect();
    let mut known: HashSet<&Path> = HashSet::new();
    // Clips whose file is not where it was, by its name and size.
    let mut lost: HashMap<(&std::ffi::OsStr, u64), Id> = HashMap::new();
    for clip in index.clips() {
        known.insert(&clip.path);
        let is_there = if clip.path.starts_with(folder) && clip.trashed.is_none() {
            there.contains(clip.path.as_path())
        } else {
            exists(&clip.path)
        };
        if !is_there {
            let name = clip.path.file_name().unwrap_or_default();
            lost.insert((name, clip.bytes), clip.id.clone());
        }
    }
    for file in &files {
        if known.contains(file.path.as_path()) {
            continue;
        }
        let name = file.path.file_name().unwrap_or_default();
        match lost.remove(&(name, file.bytes)) {
            Some(id) => changes.moved.push((id, file.path.clone())),
            None => changes.new.push(file.clone()),
        }
    }
    changes.gone = lost.into_values().collect();
    changes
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
        ]);
        let files = vec![
            file("clips/a.mp4", 1),
            file("clips/best/b.mp4", 2),
            // The same name, but not the same file.
            file("clips/best/c.mp4", 9),
        ];
        let changes = compare(Path::new("clips"), files, &index, |path| {
            path == Path::new("other/d.mp4")
        });
        assert_eq!(changes.gone, ["gone"]);
        assert_eq!(changes.moved, [("moved".into(), "clips/best/b.mp4".into())]);
        assert_eq!(changes.new, [file("clips/best/c.mp4", 9)]);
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
