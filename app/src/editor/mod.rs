//! The project that is open in the editor, and the ones on disk.
//!
//! Everything about it is dropped when the window closes, so that the tray holds nothing of it.

mod media;
mod output;
mod play;
mod stores;
mod tools;
mod work;

pub use media::AddFrom;
pub use tools::{Beats, Tool};

use crate::{
    app::App,
    error::{AppError, Kind, Result},
    paths::remove,
    store::{self, Document},
    util::{is_safe_id, lock, new_id, Id},
};
use serde::Serialize;
use snapclutch_media::Cancel;
use snapclutch_montage::{render::Rasters, Content, Media, Project};
use snapclutch_studio::Live;
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
};
use stores::Stores;
use work::Work;

const PROJECT: &str = "project.json";
/// Downloads and what the tools make, in the folder of the project.
const FILES: &str = "files";

#[derive(Default)]
pub struct Editor {
    open: Mutex<Option<Arc<Open>>>,
    player: play::Player,
    stores: Stores,
    gpu: output::Card,
}

/// An open project.
struct Open {
    project: Mutex<Arc<Project>>,
    /// The side of it that is heard, with the decoded sounds.
    live: Arc<Live>,
    folder: PathBuf,
    /// Texts that the window drew.
    rasters: Mutex<Rasters>,
    work: Mutex<Work>,
    /// Some work was finished.
    done: Condvar,
    /// Ends the work when the project is closed.
    closing: Cancel,
}

impl Open {
    fn project(&self) -> Arc<Project> {
        lock(&self.project).clone()
    }

    fn set(&self, project: Project) {
        self.live.set(project.sound_project());
        *lock(&self.project) = Arc::new(project);
    }

    fn files(&self) -> PathBuf {
        self.folder.join(FILES)
    }

    /// Also one that the window has just asked for and not put into the project yet.
    fn media(&self, id: &str) -> Result<Media> {
        let known = self.project().media(id).cloned();
        known
            .or_else(|| lock(&self.work).added(id))
            .ok_or_else(AppError::not_found)
    }
}

/// `ProjectInfo` of the window.
#[derive(Clone, Debug, Serialize)]
pub struct ProjectInfo {
    id: Id,
    name: String,
    clip: Option<Id>,
    duration: f64,
    /// Milliseconds since 1970.
    changed: u64,
    /// An address of the `snap` protocol.
    thumbnail: Option<String>,
}

fn read(folder: &Path) -> Result<Project> {
    let file = folder.join(PROJECT);
    let text = |path: &Path| fs::read_to_string(path).map_err(AppError::from);
    let mut project = Project::read(&text(&file)?).or_else(|error| {
        // The version before the last change.
        let backup = text(&file.with_extension("json.bak")).ok();
        let backup = backup.and_then(|text| Project::read(&text).ok());
        backup.ok_or_else(|| AppError::unsupported(error))
    })?;
    keep_safe(&mut project);
    Ok(project)
}

/// Ids become names of files.
fn keep_safe(project: &mut Project) {
    project.media.retain(|media| is_safe_id(&media.id));
}

fn is_empty(project: &Project) -> bool {
    project.media.is_empty()
        && project.pictures.iter().all(|track| track.clips.is_empty())
        && project.sounds.iter().all(|track| track.clips.is_empty())
}

/// Deletes downloads that the project does not list any more. While it was open they served to undo.
fn drop_unused(project: &Project, files: &Path) {
    for file in fs::read_dir(files).into_iter().flatten().flatten() {
        let path = file.path();
        if !project.media.iter().any(|media| media.path == path) {
            let _ = remove(&path);
        }
    }
}

impl Editor {
    pub fn is_open(&self) -> bool {
        lock(&self.open).is_some()
    }

    fn open(&self) -> Result<Arc<Open>> {
        lock(&self.open).clone().ok_or_else(AppError::not_found)
    }
}

impl App {
    fn project_folder(&self, id: &str) -> Result<PathBuf> {
        if is_safe_id(id) {
            Ok(self.paths.projects().join(id))
        } else {
            Err(AppError::not_found())
        }
    }

    /// Which project to go back to.
    fn last_project_file(&self) -> PathBuf {
        self.paths.projects().join("last")
    }

    /// The open project, or the one that was open last.
    pub fn current_project(&self) -> Result<Option<Project>> {
        if let Ok(open) = self.editor.open() {
            return Ok(Some((*open.project()).clone()));
        }
        let Ok(id) = fs::read_to_string(self.last_project_file()) else {
            return Ok(None);
        };
        match self.open_project(id.trim()) {
            Ok(project) => Ok(Some(project)),
            Err(error) if error.kind == Kind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub fn open_project(&self, id: &str) -> Result<Project> {
        if let Ok(open) = self.editor.open() {
            let project = open.project();
            if project.id == id {
                return Ok((*project).clone());
            }
        }
        let folder = self.project_folder(id)?;
        let mut project = read(&folder)?;
        project.id = id.to_owned();
        self.follow_clip(&mut project);
        drop_unused(&project, &folder.join(FILES));
        self.enter(project, folder)
    }

    /// The file of the clip may have moved since, for example out of the trash.
    fn follow_clip(&self, project: &mut Project) {
        let clip = project.clip.as_ref().and_then(|id| self.clip(id).ok());
        let Some(clip) = clip else {
            return;
        };
        for media in &mut project.media {
            let is_same = media.path.file_stem() == clip.path.file_stem() || media.id == "m1";
            if is_same && !media.path.exists() {
                media.path.clone_from(&clip.path);
            }
        }
    }

    /// An empty project, or one with a clip of the library in it. What was made in the editor opens the
    /// way it was left.
    pub fn new_project(&self, clip: Option<&str>) -> Result<Project> {
        let clip = clip.map(|id| self.clip(id)).transpose()?;
        if let Some(id) = clip.as_ref().and_then(|clip| clip.project.as_ref()) {
            match self.open_project(id) {
                Err(error) if error.kind == Kind::NotFound => {}
                opened => return opened,
            }
        }
        let id = new_id();
        let folder = self.project_folder(&id)?;
        let project = match &clip {
            Some(clip) => Project::from_clip(clip, &id),
            None => Project {
                id,
                ..Project::default()
            },
        };
        fs::create_dir_all(&folder)?;
        self.enter(project, folder)
    }

    fn enter(&self, project: Project, folder: PathBuf) -> Result<Project> {
        self.close_project();
        let store = self
            .editor
            .stores
            .open(&self.paths.decoded(), &project.id)?;
        let open = Arc::new(Open {
            live: Arc::new(Live::new(project.sound_project(), store)),
            project: Mutex::new(Arc::new(project.clone())),
            folder,
            rasters: Mutex::default(),
            work: Mutex::default(),
            done: Condvar::new(),
            closing: Cancel::default(),
        });
        *lock(&self.editor.open) = Some(open.clone());
        fs::write(self.last_project_file(), &project.id)?;
        self.saver.mark(Document::Project);
        open.prepare(&self.handle);
        Ok(project)
    }

    /// Takes over what the window changed.
    pub fn set_project(&self, mut project: Project) -> Result<()> {
        let open = self.editor.open()?;
        if project.id != open.project().id {
            // Sent just before another one was opened.
            return Ok(());
        }
        project.tidy();
        keep_safe(&mut project);
        open.set(project);
        self.saver.mark(Document::Project);
        open.prepare(&self.handle);
        Ok(())
    }

    /// Of the open one. For the thread that writes.
    pub fn save_project(&self) -> io::Result<()> {
        match self.editor.open() {
            Ok(open) => store::save(&open.folder.join(PROJECT), &*open.project()),
            Err(_) => Ok(()),
        }
    }

    /// One without anything in it leaves nothing behind.
    pub fn close_project(&self) {
        self.stop_playing();
        if let Err(error) = self.save_project() {
            eprintln!("could not save the project: {error}");
        }
        let Some(open) = lock(&self.editor.open).take() else {
            return;
        };
        open.closing.cancel();
        if is_empty(&open.project()) {
            let _ = fs::remove_dir_all(&open.folder);
        }
        drop(open);
        self.editor.stores.tidy(&self.paths.decoded());
    }

    /// For when the window is gone.
    pub fn rest_editor(&self) {
        self.close_project();
        self.editor.player.rest();
        self.editor.gpu.rest();
        self.planning.next();
    }

    pub fn list_projects(&self) -> Vec<ProjectInfo> {
        let folders = fs::read_dir(self.paths.projects());
        let mut projects: Vec<ProjectInfo> = folders
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|folder| {
                let changed = fs::metadata(folder.path().join(PROJECT))
                    .ok()?
                    .modified()
                    .ok()?;
                let changed = changed.duration_since(std::time::UNIX_EPOCH).ok()?;
                let project = read(&folder.path()).ok()?;
                Some(ProjectInfo {
                    id: folder.file_name().into_string().ok()?,
                    duration: project.length(),
                    thumbnail: project
                        .clip
                        .as_ref()
                        .map(|clip| format!("clip-thumb/{clip}")),
                    name: project.name,
                    clip: project.clip,
                    changed: changed.as_millis() as u64,
                })
            })
            .collect();
        projects.sort_by_key(|project| std::cmp::Reverse(project.changed));
        projects
    }

    pub fn delete_project(&self, id: &str) -> Result<()> {
        let folder = self.project_folder(id)?;
        if self.editor.open().is_ok_and(|open| open.folder == folder) {
            self.close_project();
        }
        if folder.exists() {
            fs::remove_dir_all(&folder)?;
        }
        self.editor.stores.forget(&self.paths.decoded(), id);
        for file in fs::read_dir(self.paths.previews())
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = file.file_name();
            if name.to_string_lossy().starts_with(&format!("{id}-")) {
                let _ = fs::remove_file(file.path());
            }
        }
        Ok(())
    }

    /// What could not be made before may work now that the tools are there.
    pub fn retry_editor(&self) {
        if let Ok(open) = self.editor.open() {
            lock(&open.work).forgive();
            open.prepare(&self.handle);
        }
    }
}

/// Media that a picture shows. The sounds name their media themselves.
fn shows(content: &Content, media: &str) -> bool {
    matches!(content, Content::Media { media: shown } if shown == media)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::TestFolder;

    #[test]
    fn a_broken_project_falls_back_to_the_one_before() {
        let folder = TestFolder::new();
        let file = folder.0.join(PROJECT);
        assert_eq!(read(&folder.0).unwrap_err().kind, Kind::NotFound);
        let project = |name: &str| Project {
            name: name.into(),
            ..Project::default()
        };
        store::save(&file, &project("one")).unwrap();
        store::save(&file, &project("two")).unwrap();
        assert_eq!(read(&folder.0).unwrap().name, "two");
        fs::write(&file, "{ \"name\": \"thr").unwrap();
        assert_eq!(read(&folder.0).unwrap().name, "one");
    }

    #[test]
    fn unused_downloads_are_deleted() {
        let folder = TestFolder::new();
        let (kept, gone) = (folder.0.join("a.mp4"), folder.0.join("b.mp4"));
        fs::write(&kept, "x").unwrap();
        fs::write(&gone, "x").unwrap();
        let project = Project {
            media: vec![Media {
                id: "a".into(),
                path: kept.clone(),
                ..Media::default()
            }],
            ..Project::default()
        };
        drop_unused(&project, &folder.0);
        assert!(kept.exists() && !gone.exists());
        assert!(!is_empty(&project) && is_empty(&Project::default()));
    }
}
