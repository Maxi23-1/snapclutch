//! A long replay lies partly on the disk, and writing it can take half a minute. Then the window shows a job
//! for it. Short ones are done before anybody could read that.

use crate::{
    app::{self, App},
    error::Result,
    jobs::JobKind,
    util::{aside, lock, Id},
};
use snapclutch_core::{CaptureStats, Clip};
use std::{
    path::{Path, PathBuf},
    sync::{
        mpsc::{channel, RecvTimeoutError, Sender},
        Arc, Mutex,
    },
    time::Duration,
};

const SHOW_AFTER: Duration = Duration::from_millis(1200);
const LOOK_EVERY: Duration = Duration::from_millis(250);

/// Bytes that the file will have, more or less.
fn expected(stats: &CaptureStats, seconds: Option<u32>) -> u64 {
    let all = (stats.memory_bytes + stats.disk_bytes) as f64;
    let share = match seconds {
        Some(seconds) if stats.buffered > 0.0 => {
            (f64::from(seconds) / f64::from(stats.buffered)).min(1.0)
        }
        _ => 1.0,
    };
    (all * share) as u64
}

/// The recorder writes here until the file is complete.
fn unfinished(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".part");
    name.into()
}

/// Follows one save. Tell it how that ended.
pub struct Watch {
    news: Sender<Result<Id>>,
    /// What is written right now. Nothing yet while a disk wakes up.
    file: Arc<Mutex<Option<PathBuf>>>,
}

impl Watch {
    pub fn writes_to(&self, path: &Path) {
        *lock(&self.file) = Some(unfinished(path));
    }

    pub fn ended(self, result: &Result<Clip>) {
        // Nobody listens any more if it was quick.
        let _ = self.news.send(
            result
                .as_ref()
                .map(|clip| clip.id.clone())
                .map_err(Clone::clone),
        );
    }
}

impl App {
    pub(super) fn watch_save(
        &self,
        stats: &CaptureStats,
        seconds: Option<u32>,
        title: String,
    ) -> Watch {
        let (ended, news) = channel();
        let file = Arc::new(Mutex::new(None::<PathBuf>));
        let (handle, own_file) = (self.handle.clone(), file.clone());
        let size = expected(stats, seconds).max(1);
        aside("long save", move || {
            if news.recv_timeout(SHOW_AFTER) != Err(RecvTimeoutError::Timeout) {
                return;
            }
            app::with(&handle, |app| {
                let job = app.show_job(JobKind::Save, title);
                loop {
                    match news.recv_timeout(LOOK_EVERY) {
                        Err(RecvTimeoutError::Timeout) => {
                            let file = lock(&own_file).clone();
                            let file = file.and_then(|file| std::fs::metadata(file).ok());
                            let written = file.map_or(0, |file| file.len());
                            // The guess may be a little low.
                            job.progress((written as f32 / size as f32).min(0.98));
                        }
                        Ok(result) => return app.end_shown_job(&job, result),
                        Err(RecvTimeoutError::Disconnected) => {
                            return app.end_shown_job(&job, Err(crate::error::Kind::Other.into()))
                        }
                    }
                }
            });
        });
        Watch { news: ended, file }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_is_guessed_from_what_is_held() {
        let stats = CaptureStats {
            memory_bytes: 100,
            disk_bytes: 300,
            buffered: 1200.0,
            ..CaptureStats::default()
        };
        assert_eq!(expected(&stats, None), 400);
        assert_eq!(expected(&stats, Some(300)), 100);
        assert_eq!(expected(&stats, Some(9000)), 400);
        assert_eq!(expected(&CaptureStats::default(), Some(10)), 0);
        assert_eq!(unfinished(Path::new("a.mp4")), Path::new("a.mp4.part"));
    }
}
