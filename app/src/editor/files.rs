//! Where the files of projects are, and which clips of the library they need.

use super::PROJECT;
use crate::{paths::remove, util::Id};
use serde_json::Value;
use snapclutch_core::Clip;
use snapclutch_montage::{Media, Project};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

/// Clips of the library that a project needs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Used {
    ids: HashSet<Id>,
    paths: HashSet<PathBuf>,
}

impl Used {
    pub fn has(&self, clip: &Clip) -> bool {
        self.ids.contains(&clip.id) || self.paths.contains(&clip.path)
    }

    pub fn and(mut self, other: Self) -> Self {
        self.ids.extend(other.ids);
        self.paths.extend(other.paths);
        self
    }

    /// With the name of the project.
    pub fn by(project: &Project) -> (String, Self) {
        let media = project.media.iter();
        let ids = media.clone().filter_map(|media| media.clip.clone());
        let used = Self {
            ids: ids.chain(project.clip.clone()).collect(),
            paths: media.map(|media| media.path.clone()).collect(),
        };
        (project.name.clone(), used)
    }

    /// Of a project on disk. Asks for as little as possible, so that it also works for those of newer versions.
    pub fn read(folder: &Path) -> Option<(String, Self)> {
        let file = folder.join(PROJECT);
        let read = |path: &Path| serde_json::from_slice::<Value>(&fs::read(path).ok()?).ok();
        let project = read(&file).or_else(|| read(&file.with_extension("json.bak")))?;
        let media = || project["media"].as_array().into_iter().flatten();
        let clips = media().map(|media| &media["clip"]);
        let used = Self {
            ids: clips
                .chain([&project["clip"]])
                .filter_map(|id| Some(id.as_str()?.to_owned()))
                .collect(),
            paths: media()
                .filter_map(|media| Some(media["path"].as_str()?.into()))
                .collect(),
        };
        let name = project["name"].as_str().unwrap_or_default().to_owned();
        Some((name, used))
    }
}

/// Files in the folder of a project come along if that folder moves.
pub fn come_along(project: &mut Project, files: &Path) {
    for media in &mut project.media {
        let here = media.path.file_name().map(|name| files.join(name));
        if let Some(here) = here.filter(|here| !media.path.exists() && here.is_file()) {
            media.path = here;
        }
    }
}

/// Finds media again that are clips of the library, and notes which clips they are.
pub fn follow(project: &mut Project, clips: &[Clip]) {
    for media in &mut project.media {
        let is_there = media.path.exists();
        // Older projects do not say which clip a file belongs to.
        if media.clip.is_none() && is_there {
            let same = clips.iter().find(|clip| clip.path == media.path);
            media.clip = same.map(|clip| clip.id.clone());
        } else if media.clip.is_none() && media.id == "m1" {
            media.clip.clone_from(&project.clip);
        }
        let clip = media.clip.as_ref().filter(|_| !is_there);
        let clip = clip.and_then(|id| clips.iter().find(|clip| clip.id == *id));
        if let Some(clip) = clip.filter(|clip| clip.path.exists()) {
            media.path.clone_from(&clip.path);
        }
    }
}

/// Takes the files from what is known, and drops media that nobody has brought in.
pub fn correct(media: &mut Vec<Media>, known: &HashMap<Id, Media>) {
    media.retain_mut(|media| {
        let Some(known) = known.get(&media.id) else {
            return false;
        };
        media.path.clone_from(&known.path);
        media.clip.clone_from(&known.clip);
        true
    });
}

/// Deletes files that neither the project nor its backup mentions. While it was open they served to undo. Their
/// names are looked for in the text itself, because the folder may have moved, or a part of the project may be
/// unreadable.
pub fn drop_unused(folder: &Path, files: &Path) {
    let file = folder.join(PROJECT);
    let Ok(mut text) = fs::read_to_string(&file) else {
        return;
    };
    text += &fs::read_to_string(file.with_extension("json.bak")).unwrap_or_default();
    for file in fs::read_dir(files).into_iter().flatten().flatten() {
        let name = file.file_name();
        // As it is written in there.
        let name = name.to_str().map(|name| Value::from(name).to_string());
        let is_unused = name.is_some_and(|name| !text.contains(name.trim_matches('"')));
        if is_unused {
            let _ = remove(&file.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{store, util::TestFolder};

    fn media(id: &str, path: &Path) -> Media {
        Media {
            id: id.into(),
            path: path.to_owned(),
            ..Media::default()
        }
    }

    #[test]
    fn only_files_that_nobody_mentions_are_deleted() {
        let folder = TestFolder::new();
        let files = folder.0.join("files");
        fs::create_dir(&files).unwrap();
        for name in ["Käse & 'Brot'.mp4", "before.mp4", "gone.mp4"] {
            fs::write(files.join(name), "x").unwrap();
        }
        // It was saved in another place, and the folder has moved since.
        let old = Path::new("Q:/elsewhere/files");
        let project = |name: &str| Project {
            media: vec![media("a", &old.join(name))],
            ..Project::default()
        };
        let file = folder.0.join(PROJECT);
        store::save(&file, &project("before.mp4")).unwrap();
        store::save(&file, &project("Käse & 'Brot'.mp4")).unwrap();
        drop_unused(&folder.0, &files);
        assert!(files.join("before.mp4").exists() && !files.join("gone.mp4").exists());
        let mut project = project("Käse & 'Brot'.mp4");
        come_along(&mut project, &files);
        assert_eq!(project.media[0].path, files.join("Käse & 'Brot'.mp4"));
        assert!(project.media[0].path.exists());
        // Without a project nobody knows what is needed.
        fs::remove_file(&file).unwrap();
        drop_unused(&folder.0, &files);
        assert!(files.join("before.mp4").exists());
    }

    #[test]
    fn clips_are_found_again() {
        let folder = TestFolder::new();
        let place = |name: &str| folder.0.join(name);
        for name in ["first.mp4", "second.mp4", "here.mp4"] {
            fs::write(place(name), "x").unwrap();
        }
        let clip = |id: &str, name: &str| Clip {
            id: id.into(),
            path: place(name),
            ..Clip::default()
        };
        let clips = [
            clip("one", "first.mp4"),
            clip("two", "second.mp4"),
            clip("three", "here.mp4"),
        ];
        let mut project = Project {
            clip: Some("one".into()),
            media: vec![
                media("m1", &place("moved.mp4")),
                Media {
                    clip: Some("two".into()),
                    ..media("b", &place("moved too.mp4"))
                },
                media("c", &place("here.mp4")),
                media("d", &place("lost.mp4")),
            ],
            ..Project::default()
        };
        follow(&mut project, &clips);
        let paths: Vec<_> = project.media.iter().map(|media| &media.path).collect();
        assert_eq!(paths[0], &place("first.mp4"));
        assert_eq!(paths[1], &place("second.mp4"));
        assert_eq!(paths[3], &place("lost.mp4"));
        assert_eq!(project.media[2].clip.as_deref(), Some("three"));

        let file = folder.0.join(PROJECT);
        store::save(&file, &project).unwrap();
        let (_, used) = Used::read(&folder.0).unwrap();
        assert_eq!(used, Used::by(&project).1);
        assert!(clips.iter().all(|clip| used.has(clip)));
        assert!(!used.has(&clip("four", "other.mp4")));
    }

    #[test]
    fn the_window_cannot_name_files() {
        let known = HashMap::from([("a".to_owned(), media("a", Path::new("a.mp4")))]);
        let mut sent = vec![
            media("a", Path::new("//server/share/a.mp4")),
            media("b", Path::new("b.mp4")),
        ];
        correct(&mut sent, &known);
        assert_eq!(sent, [media("a", Path::new("a.mp4"))]);
    }
}
