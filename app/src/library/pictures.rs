//! Thumbnails and strips. They are made when somebody looks at them and kept in the cache.

use crate::{
    app::App,
    error::{AppError, Result},
    util::lock,
};
use snapclutch_media::Cancel;
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
    sync::{Condvar, Mutex, PoisonError},
};

const THUMBNAIL_WIDTH: u32 = 480;
/// A gallery asks for a screen full at once, and each one is a program that has to start.
const AT_ONCE: usize = 4;

#[derive(Default)]
pub struct Pictures {
    /// Names of what is being made right now.
    busy: Mutex<HashSet<String>>,
    done: Condvar,
}

impl Pictures {
    /// Waits for a place, and for anybody who makes the same.
    pub(super) fn begin(&self, name: &str) -> Turn<'_> {
        let is_full = |busy: &mut HashSet<String>| busy.len() >= AT_ONCE || busy.contains(name);
        let busy = self.done.wait_while(lock(&self.busy), is_full);
        let mut busy = busy.unwrap_or_else(PoisonError::into_inner);
        busy.insert(name.to_owned());
        Turn {
            pictures: self,
            name: name.to_owned(),
        }
    }
}

pub(super) struct Turn<'a> {
    pictures: &'a Pictures,
    name: String,
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        lock(&self.pictures.busy).remove(&self.name);
        self.pictures.done.notify_all();
    }
}

fn save(file: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let fresh = file.with_extension("new");
    fs::write(&fresh, bytes)?;
    fs::rename(fresh, file)
}

impl App {
    fn picture_file(&self, name: &str) -> PathBuf {
        self.paths.pictures().join(name)
    }

    /// The cached picture, or a new one from `make`.
    fn picture(&self, name: &str, make: impl FnOnce() -> Result<Vec<u8>>) -> Result<Vec<u8>> {
        let file = self.picture_file(name);
        if let Ok(known) = fs::read(&file) {
            return Ok(known);
        }
        let _turn = self.library.pictures.begin(name);
        // Somebody else may have made it while we waited.
        if let Ok(known) = fs::read(&file) {
            return Ok(known);
        }
        let picture = make()?;
        save(&file, &picture)?;
        Ok(picture)
    }

    pub fn clip_thumbnail(&self, id: &str) -> Result<Vec<u8>> {
        let clip = self.clip(id)?;
        self.picture(&format!("{id}.jpg"), || {
            // The first moments are often black or a menu.
            let at = clip.duration * 0.4;
            let made = self.ffmpeg().and_then(|ffmpeg| {
                let made = snapclutch_media::thumbnail(&ffmpeg, &clip.path, at, THUMBNAIL_WIDTH);
                Ok(made?)
            });
            #[cfg(windows)]
            let made = made.or_else(|error| {
                // Windows can do this as well, only not as well. It is what there is before the tools
                // have arrived.
                crate::games::thumbnail(&clip.path, THUMBNAIL_WIDTH).ok_or(error)
            });
            made
        })
    }

    /// `name` tells the strips of different files apart.
    pub fn strip(
        &self,
        name: &str,
        path: &Path,
        duration: f64,
        count: u32,
        height: u32,
    ) -> Result<Vec<u8>> {
        let (count, height) = (count.clamp(1, 60), height.clamp(16, 360) & !1);
        self.picture(&format!("{name}-{count}x{height}.jpg"), || {
            let ffmpeg = self.ffmpeg()?;
            let cancel = Cancel::default();
            Ok(snapclutch_media::strip(
                &ffmpeg, path, duration, count, height, &cancel,
            )?)
        })
    }

    pub fn clip_strip(&self, id: &str, count: u32, height: u32) -> Result<Vec<u8>> {
        let clip = self.clip(id)?;
        self.strip(id, &clip.path, clip.duration, count, height)
    }

    /// Deletes everything that was made to show a clip.
    pub fn forget_pictures(&self, id: &str) {
        for file in fs::read_dir(self.paths.pictures())
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = file.file_name();
            let rest = name.to_str().and_then(|name| name.strip_prefix(id));
            if rest.is_some_and(|rest| rest.starts_with(['.', '-'])) {
                let _ = fs::remove_file(file.path());
            }
        }
        self.forget_sounds(id);
        let _ = fs::remove_file(self.forecast_file(id));
        let _ = crate::paths::remove(&self.paths.shared().join(id));
    }
}

impl From<snapclutch_media::MediaError> for AppError {
    fn from(error: snapclutch_media::MediaError) -> Self {
        use crate::error::Kind;
        use snapclutch_media::MediaError;
        match error {
            MediaError::NeedsFfmpeg => Kind::NeedsTools.into(),
            MediaError::Cancelled => Kind::Cancelled.into(),
            MediaError::Unsupported(what) => Self::unsupported(what),
            MediaError::CannotFit(_) => Self::new(Kind::CannotFit, error),
            MediaError::DiskFull => Kind::DiskFull.into(),
            MediaError::Other(what) => Self::other(what),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::{
            atomic::{AtomicUsize, Ordering::SeqCst},
            Arc,
        },
        thread,
        time::Duration,
    };

    #[test]
    fn a_few_at_a_time_and_never_the_same_twice() {
        let pictures = Arc::new(Pictures::default());
        let (now, most) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let threads: Vec<_> = (0..12)
            .map(|n| {
                let (pictures, now, most) = (pictures.clone(), now.clone(), most.clone());
                thread::spawn(move || {
                    let _turn = pictures.begin(&(n % 6).to_string());
                    most.fetch_max(now.fetch_add(1, SeqCst) + 1, SeqCst);
                    thread::sleep(Duration::from_millis(5));
                    now.fetch_sub(1, SeqCst);
                })
            })
            .collect();
        threads
            .into_iter()
            .for_each(|thread| thread.join().unwrap());
        assert!(most.load(SeqCst) <= AT_ONCE);
        assert!(lock(&pictures.busy).is_empty());
    }
}
