//! The project that is open in the editor, and the ones on disk.
//!
//! Everything about it is dropped when the window closes, so that the tray holds nothing of it.

mod files;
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
    store::{self, Document},
    util::{is_safe_id, lock, new_id, Id},
};
use files::Used;
use serde::Serialize;
use snapclutch_core::Clip;
use snapclutch_media::Cancel;
use snapclutch_montage::{render::Rasters, Content, Media, Project, ReadError};
use snapclutch_studio::Live;
use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc, Condvar, Mutex,
    },
    time::SystemTime,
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
    /// The window and the thread that saves may both want to write the project.
    saving: Mutex<()>,
    /// Somebody was told that it cannot be saved.
    is_unsaved: AtomicBool,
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
    /// All media that it had since it was opened. The window only names them.
    known: Mutex<HashMap<Id, Media>>,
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

    /// Takes in one that the window is about to put into the project.
    fn add(&self, media: Media) {
        lock(&self.known).insert(media.id.clone(), media.clone());
        lock(&self.work).add(media);
    }

    /// The window arranges media, but which files they are is not up to it.
    fn check(&self, project: &mut Project) {
        files::correct(&mut project.media, &lock(&self.known));
    }

    /// Clips of the library are somewhere else now. True if it has one of them.
    fn follow(&self, clips: &[Clip]) -> bool {
        let mut has_moved = false;
        for media in lock(&self.known).values_mut() {
            let clip = clips
                .iter()
                .find(|clip| media.clip.as_ref() == Some(&clip.id));
            if let Some(clip) = clip.filter(|clip| clip.path != media.path) {
                media.path.clone_from(&clip.path);
                has_moved = true;
            }
        }
        if has_moved {
            let mut project = (*self.project()).clone();
            self.check(&mut project);
            *lock(&self.project) = Arc::new(project);
        }
        has_moved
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

/// Also says whether it is the version before the last change, because the last one is broken.
fn read(folder: &Path) -> Result<(Project, bool)> {
    let file = folder.join(PROJECT);
    let read = |path: &Path| {
        let bytes = fs::read(path)?;
        Project::read(&String::from_utf8_lossy(&bytes)).map_err(|error| match error {
            ReadError::TooNew(_) => AppError::new(Kind::TooNew, error),
            ReadError::Broken(_) => AppError::unsupported(error),
        })
    };
    let (mut project, is_old) = match read(&file) {
        Ok(project) => (project, false),
        // One of a newer version is fine as it is. The older one would replace it.
        Err(error) if matches!(error.kind, Kind::Unsupported | Kind::NotFound) => {
            match read(&file.with_extension("json.bak")) {
                Ok(project) => (project, true),
                Err(_) => return Err(error),
            }
        }
        Err(error) => return Err(error),
    };
    keep_safe(&mut project);
    Ok((project, is_old))
}

/// A project for the list, and when it was saved. One that cannot be opened is there too, with what is known of it,
/// because it is not gone, and opening it says what is wrong.
fn describe(folder: &Path) -> Option<(Project, SystemTime)> {
    let file = folder.join(PROJECT);
    let saved = fs::metadata(&file).or_else(|_| fs::metadata(file.with_extension("json.bak")));
    let changed = saved.ok()?.modified().ok()?;
    let project = match read(folder) {
        Ok((project, _)) => project,
        Err(_) => Project {
            name: Used::read(folder).map_or(String::new(), |(name, _)| name),
            ..Project::default()
        },
    };
    Some((project, changed))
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
        let (mut project, is_old) = read(&folder)?;
        project.id = id.to_owned();
        let files = folder.join(FILES);
        files::come_along(&mut project, &files);
        self.follow_clips(&mut project);
        if is_old {
            // It must not become the backup of what is good.
            let broken = folder.join(PROJECT);
            let _ = fs::rename(&broken, broken.with_extension("json.damaged"));
        } else {
            files::drop_unused(&folder, &files);
        }
        self.enter(project, folder)
    }

    /// Files of clips may have moved since, for example into the trash or out of it.
    fn follow_clips(&self, project: &mut Project) {
        match self.all_clips() {
            Ok(clips) => files::follow(project, &clips),
            Err(error) => eprintln!("could not look for the clips of a project: {error:?}"),
        }
    }

    /// Tells the open project where clips have gone.
    pub fn clips_moved(&self, clips: &[Clip]) {
        if self.editor.open().is_ok_and(|open| open.follow(clips)) {
            self.saver.mark(Document::Project);
        }
    }

    /// What the projects need, each with its name.
    pub fn projects_and_files(&self) -> Vec<(String, Used)> {
        let open = self
            .editor
            .open()
            .ok()
            .map(|open| (open.folder.clone(), open.project()));
        let folders = fs::read_dir(self.paths.projects());
        let mut all: Vec<_> = folders
            .into_iter()
            .flatten()
            .flatten()
            .map(|folder| folder.path())
            .filter(|folder| open.as_ref().is_none_or(|(it, _)| it != folder))
            .filter_map(|folder| Used::read(&folder))
            .collect();
        all.extend(open.map(|(_, project)| Used::by(&project)));
        all
    }

    /// Clips that some project needs.
    pub fn clips_in_projects(&self) -> Used {
        self.projects_and_files()
            .into_iter()
            .fold(Used::default(), |all, (_, used)| all.and(used))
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
        self.enter(project, folder)
    }

    fn enter(&self, project: Project, folder: PathBuf) -> Result<Project> {
        self.close_project()?;
        fs::create_dir_all(&folder)?;
        let store = self
            .editor
            .stores
            .open(&self.paths.decoded(), &project.id)?;
        let known = project.media.iter().cloned();
        let known = known.map(|media| (media.id.clone(), media)).collect();
        let open = Arc::new(Open {
            live: Arc::new(Live::new(project.sound_project(), store)),
            project: Mutex::new(Arc::new(project.clone())),
            folder,
            rasters: Mutex::default(),
            work: Mutex::default(),
            done: Condvar::new(),
            closing: Cancel::default(),
            known: Mutex::new(known),
        });
        *lock(&self.editor.open) = Some(open.clone());
        if let Err(error) = fs::write(self.last_project_file(), &project.id) {
            eprintln!("the next start will not come back to this project: {error}");
        }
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
        open.check(&mut project);
        open.set(project);
        self.saver.mark(Document::Project);
        open.prepare(&self.handle);
        Ok(())
    }

    /// The open one, if there is something in it.
    pub fn save_project(&self) -> io::Result<()> {
        let _one = lock(&self.editor.saving);
        let Ok(open) = self.editor.open() else {
            return Ok(());
        };
        let project = open.project();
        let file = open.folder.join(PROJECT);
        if is_empty(&project) && !file.exists() {
            return Ok(());
        }
        fs::create_dir_all(&open.folder)?;
        store::save(&file, &*project)
    }

    /// Says once that the work of the user is not on the disk.
    pub fn tell_about_saving(&self, saved: &io::Result<()>) {
        let was_unsaved = self.editor.is_unsaved.swap(saved.is_err(), Relaxed);
        if let Err(error) = saved {
            if !was_unsaved {
                let error = io::Error::from(error.kind());
                self.tell_window("unsaved", || AppError::from(error));
            }
        }
    }

    /// Names of projects that need one of these clips.
    pub fn projects_with(&self, ids: &[Id]) -> Result<Vec<String>> {
        let mut clips = self.all_clips()?;
        clips.retain(|clip| ids.contains(&clip.id));
        let mut projects = self.projects_and_files();
        projects.retain(|(_, used)| clips.iter().any(|clip| used.has(clip)));
        Ok(projects.into_iter().map(|(name, _)| name).collect())
    }

    /// It stays open if it cannot be saved, because then it is nowhere else.
    pub fn close_project(&self) -> Result<()> {
        self.stop_playing();
        while let Ok(open) = self.editor.open() {
            let project = open.project();
            self.save_project()?;
            // The window may have sent another change meanwhile.
            if Arc::ptr_eq(&project, &open.project()) {
                self.drop_project();
            }
        }
        Ok(())
    }

    /// One without anything in it leaves nothing behind.
    fn drop_project(&self) {
        let Some(open) = lock(&self.editor.open).take() else {
            return;
        };
        open.closing.cancel();
        if is_empty(&open.project()) {
            let _ = fs::remove_dir_all(&open.folder);
        }
        drop(open);
        self.editor.stores.tidy(&self.paths.decoded());
        stores::tidy_previews(&self.paths.previews());
    }

    /// For when the window is gone.
    pub fn rest_editor(&self) {
        if let Err(error) = self.close_project() {
            // The window finds it again as it was left.
            eprintln!("the project stays open: {error:?}");
        }
        self.editor.player.rest();
        self.editor.gpu.rest();
        self.planning.stop();
    }

    pub fn list_projects(&self) -> Vec<ProjectInfo> {
        let folders = fs::read_dir(self.paths.projects());
        let mut projects: Vec<ProjectInfo> = folders
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|folder| {
                let (project, changed) = describe(&folder.path())?;
                let changed = changed.duration_since(std::time::UNIX_EPOCH).ok()?;
                let id = folder.file_name().into_string().ok()?;
                Some(ProjectInfo {
                    id,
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
            self.stop_playing();
            self.drop_project();
        }
        if folder.exists() {
            fs::remove_dir_all(&folder)?;
        }
        self.forget_pictures(id);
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
        let (project, is_old) = read(&folder.0).unwrap();
        assert_eq!((project.name.as_str(), is_old), ("two", false));
        fs::write(&file, "{ \"name\": \"thr").unwrap();
        let (project, is_old) = read(&folder.0).unwrap();
        assert_eq!((project.name.as_str(), is_old), ("one", true));
        // The power went out between two steps of saving.
        fs::remove_file(&file).unwrap();
        assert_eq!(read(&folder.0).unwrap().0.name, "one");
    }

    #[test]
    fn a_project_of_a_newer_version_is_left_alone() {
        let folder = TestFolder::new();
        let file = folder.0.join(PROJECT);
        let project = Project::default();
        store::save(&file, &project).unwrap();
        store::save(&file, &project).unwrap();
        fs::write(&file, r#"{ "version": 99, "name": "Later" }"#).unwrap();
        assert_eq!(read(&folder.0).unwrap_err().kind, Kind::TooNew);
        assert_eq!(describe(&folder.0).unwrap().0.name, "Later");
    }

    #[test]
    fn what_cannot_be_opened_is_still_on_the_list() {
        let folder = TestFolder::new();
        assert!(describe(&folder.0).is_none());
        let file = folder.0.join(PROJECT);
        fs::write(file.with_extension("json.bak"), r#"{ "name": "Before" }"#).unwrap();
        assert_eq!(describe(&folder.0).unwrap().0.name, "Before");
        fs::write(file.with_extension("json.bak"), "torn").unwrap();
        fs::write(&file, "torn").unwrap();
        assert_eq!(describe(&folder.0).unwrap().0.name, "");
    }
}
