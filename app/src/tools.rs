//! The programs that are fetched once: FFmpeg for editing, and what downloads from sites. Recording works
//! without them.

use crate::{
    app::App,
    error::{AppError, Kind, Result},
    jobs::{Finished, JobKind},
    util::{lock, Id},
};
use snapclutch_media::{Cancel, Ffmpeg};
use std::{future::Future, path::Path, sync::Mutex, time::Duration};

/// How much of the progress is FFmpeg, by its size.
const FFMPEG_SHARE: f32 = 0.7;

#[derive(Default)]
pub struct Tools {
    /// Where FFmpeg was found.
    ffmpeg: Mutex<Option<Ffmpeg>>,
    /// The job that fetches them.
    job: Mutex<Option<Id>>,
}

/// Whether a version of a tool is in our own folder. Does not say that it works.
fn is_there(tools: &Path, name: &str) -> bool {
    std::fs::read_dir(tools.join(name)).is_ok_and(|mut versions| {
        versions.any(|version| {
            version.is_ok_and(|version| !version.file_name().to_string_lossy().starts_with('.'))
        })
    })
}

/// Whether the user has a program of this name.
fn is_installed(name: &str) -> bool {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let folders = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&folders).any(|folder| folder.join(&file).is_file())
}

impl App {
    /// Not on a thread of the runtime.
    pub fn ffmpeg(&self) -> Result<Ffmpeg> {
        if let Some(known) = lock(&self.tools.ffmpeg)
            .as_ref()
            .filter(|known| known.path.is_file())
        {
            return Ok(known.clone());
        }
        let path = tauri::async_runtime::block_on(self.sources().ffmpeg());
        let ffmpeg = Ffmpeg {
            path: path.ok_or(Kind::NeedsTools)?,
        };
        *lock(&self.tools.ffmpeg) = Some(ffmpeg.clone());
        Ok(ffmpeg)
    }

    /// Whether the tools seem to be there, for a window that must not wait. Asking them takes a while.
    pub fn seems_to_have_tools(&self) -> bool {
        let folder = self.paths.root.join("tools");
        is_there(&folder, "yt-dlp") && (is_there(&folder, "ffmpeg") || is_installed("ffmpeg"))
    }

    fn has_tools(&self) -> bool {
        // What downloads needs a network client to be asked, which most starts can do without.
        let folder = self.paths.root.join("tools");
        let has_all = is_there(&folder, "yt-dlp") && is_there(&folder, "ffmpeg");
        has_all
            || (self.ffmpeg().is_ok()
                && tauri::async_runtime::block_on(self.sources().tools_status()).ready)
    }

    /// For the start. The window shows it as a job, and a failure waits for the next start.
    pub fn fetch_missing_tools(&self) {
        if !self.has_tools() {
            self.install_tools();
        }
    }

    /// One at a time, so a second request gets the job of the first.
    pub fn install_tools(&self) -> Id {
        let mut job = lock(&self.tools.job);
        // One that was cancelled while it waited never got to say that it is over.
        if let Some(id) = job.as_ref().filter(|id| self.jobs.goes_on(id)) {
            return id.clone();
        }
        let id = self.start_job(JobKind::Tools, "", |app, tracker| {
            let result = app.fetch_tools(&tracker.cancel, |done| tracker.progress(done));
            lock(&app.tools.job).take();
            lock(&app.tools.ffmpeg).take();
            app.retry_editor();
            if let Err(error) = app.rescue_recording() {
                eprintln!("a recording waits to be rescued: {error:?}");
            }
            app.rest_sources();
            result.map(|()| Finished::default())
        });
        *job = Some(id.clone());
        id
    }

    fn fetch_tools(&self, cancel: &Cancel, progress: impl Fn(f32) + Send + Sync) -> Result<()> {
        let sources = self.sources();
        let ffmpeg = sources.install_ffmpeg(|done| progress(done * FFMPEG_SHARE));
        let ffmpeg = self.wait_for(ffmpeg, cancel);
        if ffmpeg
            .as_ref()
            .is_err_and(|error| error.kind == Kind::Cancelled)
        {
            return ffmpeg.map(drop);
        }
        let rest = 1.0 - FFMPEG_SHARE;
        let others = sources.install_tools(|done| progress(FFMPEG_SHARE + done * rest));
        self.wait_for(others, cancel)?;
        self.note_new_tools();
        // One that the user has installed is as good.
        match ffmpeg {
            Err(error) if self.ffmpeg().is_err() => Err(error),
            _ => Ok(()),
        }
    }

    /// Runs something that waits for the network. Not on a thread of the runtime.
    pub fn wait_for<T, E: Into<AppError>>(
        &self,
        work: impl Future<Output = std::result::Result<T, E>>,
        cancel: &Cancel,
    ) -> Result<T> {
        const LOOK_EVERY: Duration = Duration::from_millis(150);
        tauri::async_runtime::block_on(async {
            let mut work = std::pin::pin!(work);
            loop {
                // Dropping the work ends the download.
                match tokio::time::timeout(LOOK_EVERY, work.as_mut()).await {
                    Ok(result) => return result.map_err(Into::into),
                    Err(_) if cancel.is_cancelled() => return Err(Kind::Cancelled.into()),
                    Err(_) => {}
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::TestFolder;
    use std::fs;

    #[test]
    fn unfinished_versions_do_not_count() {
        let folder = TestFolder::new();
        assert!(!is_there(&folder.0, "ffmpeg"));
        fs::create_dir_all(folder.0.join("ffmpeg/.new-8.0")).unwrap();
        assert!(!is_there(&folder.0, "ffmpeg"));
        fs::create_dir_all(folder.0.join("ffmpeg/8.0")).unwrap();
        assert!(is_there(&folder.0, "ffmpeg"));
    }
}
