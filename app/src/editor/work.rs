//! What happens in the background while a project is open: sounds are decoded, and videos that a web view
//! cannot show get a lighter copy.

use super::{shows, Open};
use crate::{
    app::{self, App},
    error::{AppError, Kind, Result},
    util::{lock, Id},
};
use serde::Serialize;
use snapclutch_media::{Cancel, Ffmpeg, MediaError};
use snapclutch_montage::{Media, Project};
use snapclutch_studio::Store;
use std::{
    collections::HashSet,
    fs, io,
    path::PathBuf,
    sync::{Arc, PoisonError},
    time::{Duration, Instant},
};
use tauri::AppHandle;

/// How often the window hears about something that grows.
const NEWS_EVERY: Duration = Duration::from_millis(90);

/// Everything goes by the name that the window knows: `<media>.<stream>` for a sound, `<media>` for the
/// video of a media.
#[derive(Default)]
pub struct Work {
    /// Media that the project does not list yet, because the window has just asked for them.
    added: Vec<Media>,
    busy: HashSet<String>,
    failed: HashSet<String>,
    /// Videos that can be shown, either by themselves or as a copy.
    shown: HashSet<Id>,
    workers: usize,
}

impl Work {
    pub fn added(&self, id: &str) -> Option<Media> {
        self.added.iter().find(|media| media.id == id).cloned()
    }

    pub fn add(&mut self, media: Media) {
        self.added.push(media);
    }

    /// Lets everything that failed be tried again.
    pub fn forgive(&mut self) {
        self.failed.clear();
    }
}

#[derive(Debug)]
enum Task {
    Decode {
        media: Media,
        stream: u32,
        name: String,
    },
    /// A sound at the speed and pitch of a clip, under this name.
    Stretch {
        sound: String,
        speed: f64,
        pitch: f64,
        name: String,
    },
    /// Finds out whether the web view can show it, and makes a copy if not.
    Show(Media),
}

impl Task {
    fn name(&self) -> &str {
        match self {
            Self::Decode { name, .. } | Self::Stretch { name, .. } => name,
            Self::Show(media) => &media.id,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
enum MediaState {
    /// The start of it can be heard and drawn.
    Growing,
    Ready,
    Failed,
}

#[derive(Clone, Debug, Serialize)]
struct MediaNews {
    name: String,
    state: MediaState,
    /// Seconds there are.
    duration: f64,
}

fn tell(handle: &AppHandle, name: &str, state: MediaState, duration: f64) {
    app::with(handle, |app| {
        app.tell_window("media", || MediaNews {
            name: name.to_owned(),
            state,
            duration,
        })
    });
}

/// What is still missing and nobody works on. Sounds come first, because they are quick and everything
/// else waits for them.
fn waiting(project: &Project, work: &Work, has: impl Fn(&str) -> bool) -> Vec<Task> {
    let is_free = |name: &str| !work.busy.contains(name) && !work.failed.contains(name);
    let media = || project.media.iter().chain(&work.added);
    let mut names = HashSet::new();
    let mut tasks = Vec::new();
    for media in media() {
        for stream in 0..media.sounds.len() as u32 {
            let name = format!("{}.{stream}", media.id);
            if names.insert(name.clone()) && is_free(&name) && !has(&name) {
                let media = media.clone();
                tasks.push(Task::Decode {
                    media,
                    stream,
                    name,
                });
            }
        }
    }
    for clip in project.sounds.iter().flat_map(|track| &track.clips) {
        let name = Store::variant(&clip.media, clip.speed, clip.pitch);
        let is_new = name != clip.media && names.insert(name.clone());
        if is_new && is_free(&name) && !has(&name) && has(&clip.media) {
            tasks.push(Task::Stretch {
                sound: clip.media.clone(),
                speed: clip.speed,
                pitch: clip.pitch,
                name,
            });
        }
    }
    let is_seen = |id: &str| {
        let mut clips = project.pictures.iter().flat_map(|track| &track.clips);
        clips.any(|clip| shows(&clip.content, id))
    };
    let mut videos: Vec<_> = media()
        .filter(|media| media.kind == "video" && !work.shown.contains(&media.id))
        .filter(|media| is_free(&media.id) && names.insert(media.id.clone()))
        .collect();
    videos.sort_by_key(|media| !is_seen(&media.id));
    tasks.extend(videos.into_iter().cloned().map(Task::Show));
    tasks
}

impl Open {
    fn waiting(&self, work: &Work) -> Vec<Task> {
        if self.closing.is_cancelled() {
            return Vec::new();
        }
        // Looked up again every time, because the user goes on working meanwhile.
        waiting(&self.project(), work, |name| {
            self.live.store.get(name).is_some()
        })
    }

    /// Sees to it that what is missing gets made, on as many threads as there is work for. Safe to call
    /// as often as things change.
    pub fn prepare(self: &Arc<Self>, handle: &AppHandle) {
        let cores = std::thread::available_parallelism().map_or(2, usize::from);
        let most = (cores / 2).clamp(1, 4);
        let mut work = lock(&self.work);
        let wanted = self.waiting(&work).len().min(most - work.workers);
        for _ in 0..wanted {
            let (open, handle) = (self.clone(), handle.clone());
            let thread = std::thread::Builder::new().name("decoder".into());
            let started = thread.spawn(move || {
                snapclutch_playback::work_quietly();
                open.work_off(&handle);
            });
            work.workers += usize::from(started.is_ok());
        }
    }

    fn work_off(self: &Arc<Self>, handle: &AppHandle) {
        loop {
            let task = {
                let mut work = lock(&self.work);
                let Some(task) = self.waiting(&work).into_iter().next() else {
                    work.workers -= 1;
                    break;
                };
                work.busy.insert(task.name().to_owned());
                task
            };
            let made = self.make(handle, &task);
            {
                let mut work = lock(&self.work);
                work.busy.remove(task.name());
                match (&made, &task) {
                    (Err(_), _) => {
                        work.failed.insert(task.name().to_owned());
                    }
                    (Ok(_), Task::Show(media)) => {
                        work.shown.insert(media.id.clone());
                    }
                    _ => {}
                }
            }
            self.done.notify_all();
            match made {
                Ok(duration) => {
                    self.live.arrived();
                    tell(handle, task.name(), MediaState::Ready, duration);
                }
                Err(error) if error.kind == Kind::Cancelled => {}
                Err(error) => {
                    eprintln!("editor: {}: {error:?}", task.name());
                    tell(handle, task.name(), MediaState::Failed, 0.0);
                }
            }
            // There may be work now that had to wait for this.
            self.prepare(handle);
        }
        self.done.notify_all();
    }

    /// Returns how many seconds there are now.
    fn make(&self, handle: &AppHandle, task: &Task) -> Result<f64> {
        let store = &self.live.store;
        match task {
            Task::Stretch {
                sound,
                speed,
                pitch,
                name,
            } => {
                store.make_variant(sound, *speed, *pitch)?;
                Ok(store.get(name).map_or(0.0, |pcm| pcm.duration()))
            }
            Task::Decode {
                media,
                stream,
                name,
            } => {
                let ffmpeg = app::with(handle, App::ffmpeg)?;
                self.decode(handle, &ffmpeg, media, *stream, name)
            }
            Task::Show(media) => {
                let ffmpeg = app::with(handle, App::ffmpeg)?;
                self.show(handle, &ffmpeg, media)?;
                Ok(media.duration)
            }
        }
    }

    fn decode(
        &self,
        handle: &AppHandle,
        ffmpeg: &Ffmpeg,
        media: &Media,
        stream: u32,
        name: &str,
    ) -> Result<f64> {
        let mut told: Option<Instant> = None;
        let mut problem = None;
        let written = self.live.store.write(name, |writer| {
            let mut take = |samples: &[f32]| {
                writer.push(samples.as_chunks::<2>().0)?;
                let duration = writer.begun().duration();
                if duration > 0.0 && told.is_none_or(|at| at.elapsed() > NEWS_EVERY) {
                    if told.is_none() {
                        self.live.arrived();
                    }
                    told = Some(Instant::now());
                    tell(handle, name, MediaState::Growing, duration);
                }
                Ok(())
            };
            let cancel = &self.closing;
            let read = snapclutch_media::extract_sound(
                ffmpeg,
                &media.path,
                stream,
                0.0,
                None,
                cancel,
                &mut take,
            );
            read.map_err(|error| {
                problem = Some(error);
                io::Error::other("it cannot be read")
            })
        });
        match (written, problem) {
            (Ok(pcm), _) => Ok(pcm.duration()),
            (Err(_), Some(error)) => Err(error.into()),
            (Err(error), None) => Err(error.into()),
        }
    }

    fn show(&self, handle: &AppHandle, ffmpeg: &Ffmpeg, media: &Media) -> Result<()> {
        let copy = app::with(handle, |app| {
            app.preview_file(&self.project().id, &media.id)
        });
        if copy.exists() {
            super::stores::touch(&copy);
            return Ok(());
        }
        let info = snapclutch_media::probe(ffmpeg, &media.path)?;
        if !snapclutch_media::needs_preview_copy(&info) {
            return Ok(());
        }
        fs::create_dir_all(copy.parent().unwrap_or(&copy))?;
        let mut told = Instant::now();
        let mut progress = |done: f32| {
            if told.elapsed() > NEWS_EVERY {
                told = Instant::now();
                let duration = media.duration * f64::from(done);
                tell(handle, &media.id, MediaState::Growing, duration);
            }
        };
        let cancel: &Cancel = &self.closing;
        snapclutch_media::preview_copy(ffmpeg, &media.path, &info, &copy, cancel, &mut progress)?;
        Ok(())
    }

    /// Waits until a sound has been made or cannot be.
    pub fn settle(&self, name: &str) {
        let is_missing = |work: &mut Work| {
            let is_waiting =
                |work: &Work| self.waiting(work).iter().any(|task| task.name() == name);
            work.workers > 0 && (work.busy.contains(name) || is_waiting(work))
        };
        let settled = self.done.wait_while(lock(&self.work), is_missing);
        drop(settled.unwrap_or_else(PoisonError::into_inner));
    }
}

impl App {
    /// Where the lighter copy of a video is, if it needs one.
    pub fn preview_file(&self, project: &str, media: &str) -> PathBuf {
        self.paths.previews().join(format!("{project}-{media}.mp4"))
    }
}

impl From<AppError> for MediaError {
    fn from(error: AppError) -> Self {
        MediaError::Other(error.detail.unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use snapclutch_core::{Clip, TrackInfo};

    fn project() -> Project {
        let track = |index| TrackInfo {
            index,
            role: None,
            name: String::new(),
        };
        let clip = Clip {
            id: "c".into(),
            duration: 10.0,
            tracks: vec![track(0), track(1)],
            ..Clip::default()
        };
        Project::from_clip(&clip, "p")
    }

    fn names(tasks: &[Task]) -> Vec<&str> {
        tasks.iter().map(Task::name).collect()
    }

    #[test]
    fn sounds_come_first_and_nothing_twice() {
        let mut project = project();
        let mut work = Work::default();
        assert_eq!(
            names(&waiting(&project, &work, |_| false)),
            ["m1.0", "m1.1", "m1"]
        );
        work.busy.insert("m1.0".into());
        work.failed.insert("m1.1".into());
        work.shown.insert("m1".into());
        assert!(waiting(&project, &work, |_| false).is_empty());
        work.forgive();
        assert_eq!(names(&waiting(&project, &work, |_| false)), ["m1.1"]);

        // Another speed is made from the sound, so it has to wait for it.
        project.sounds[0].clips[0].speed = 2.0;
        let work = Work::default();
        let left = waiting(&project, &work, |_| false);
        assert!(!left.iter().any(|task| matches!(task, Task::Stretch { .. })));
        let left = waiting(&project, &work, |name| !name.contains("-s"));
        assert!(matches!(&left[0], Task::Stretch { sound, .. } if sound == "m1.0"));
    }

    #[test]
    fn media_that_were_just_added_are_made_too() {
        let mut work = Work::default();
        work.add(Media {
            id: "new".into(),
            kind: "audio".into(),
            sounds: vec![String::new()],
            ..Media::default()
        });
        let left = waiting(&Project::default(), &work, |_| false);
        assert_eq!(names(&left), ["new.0"]);
        assert!(work.added("new").is_some() && work.added("old").is_none());
    }
}
