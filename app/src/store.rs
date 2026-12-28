//! JSON files that survive crashes and power cuts.

use serde::{de::DeserializeOwned, Serialize};
use std::{
    fs, io,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        mpsc::{channel, RecvTimeoutError, Sender},
        Mutex,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// Changes arriving within this time are written together.
const DELAY: Duration = Duration::from_millis(400);
/// When something that could not be saved is tried again: the disk may have room by then, even if nothing changes.
const TRY_AGAIN: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 30 });

fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

/// Reads `path`, or its backup if it is damaged, or starts empty. A damaged file is kept aside.
pub fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    find(path).unwrap_or_default()
}

/// `None` if it was never saved, or if neither the file nor its backup can be read.
pub fn find<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let read = |path: &Path| -> Option<T> { serde_json::from_slice(&fs::read(path).ok()?).ok() };
    if let Some(value) = read(path) {
        return Some(value);
    }
    if path.exists() {
        // Must not become the backup on the next save.
        let _ = fs::rename(path, beside(path, ".damaged"));
    }
    read(&beside(path, ".bak"))
}

/// Replaces `path` in one step, keeping the previous version as a backup.
pub fn save<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let fresh = beside(path, ".new");
    let mut file = fs::File::create(&fresh)?;
    file.write_all(&serde_json::to_vec(value)?)?;
    file.sync_all()?;
    drop(file);
    if path.exists() {
        let backup = beside(path, ".bak");
        // On a full disk the new version counts more than the one before. Half a backup would be worse than none.
        if fs::copy(path, &backup).is_err() {
            let _ = fs::remove_file(backup);
        }
    }
    fs::rename(fresh, path)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Document {
    Settings,
    /// Which games were seen, and what is different for them.
    Games,
    /// The one in the editor.
    Project,
}

/// Writes changed documents a moment later on its own thread, which sleeps in between.
pub struct Saver {
    changed: Mutex<Option<Sender<Document>>>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Saver {
    /// `write` says whether the document is saved now.
    pub fn new(write: impl Fn(Document) -> bool + Send + 'static) -> Self {
        let (changed, inbox) = channel::<Document>();
        let thread = std::thread::spawn(move || {
            let mut pending = Vec::new();
            loop {
                let first = if pending.is_empty() {
                    inbox.recv().map_err(RecvTimeoutError::from)
                } else {
                    inbox.recv_timeout(TRY_AGAIN)
                };
                let mut closing = first == Err(RecvTimeoutError::Disconnected);
                if let Ok(document) = first {
                    if !pending.contains(&document) {
                        pending.push(document);
                    }
                }
                let due = Instant::now() + DELAY;
                while !closing {
                    match inbox.recv_timeout(due.saturating_duration_since(Instant::now())) {
                        Ok(document) if pending.contains(&document) => {}
                        Ok(document) => pending.push(document),
                        Err(RecvTimeoutError::Timeout) => break,
                        Err(RecvTimeoutError::Disconnected) => closing = true,
                    }
                }
                pending.retain(|&document| !write(document));
                if closing {
                    return;
                }
            }
        });
        Self {
            changed: Mutex::new(Some(changed)),
            thread: Mutex::new(Some(thread)),
        }
    }

    pub fn mark(&self, document: Document) {
        if let Some(changed) = &*crate::util::lock(&self.changed) {
            let _ = changed.send(document);
        }
    }

    /// Writes what is pending and ends the thread.
    pub fn finish(&self) {
        crate::util::lock(&self.changed).take();
        if let Some(thread) = crate::util::lock(&self.thread).take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::TestFolder;
    use std::sync::Arc;

    #[test]
    fn a_damaged_file_falls_back_to_the_backup() {
        let folder = TestFolder::new();
        let path = folder.0.join("games.json");
        save(&path, &vec![1]).unwrap();
        save(&path, &vec![1, 2]).unwrap();
        assert_eq!(load::<Vec<u32>>(&path), [1, 2]);

        fs::write(&path, b"[1, 2, 3").unwrap();
        assert_eq!(load::<Vec<u32>>(&path), [1]);
        assert!(folder.0.join("games.json.damaged").exists());

        // The damaged version must not replace the good backup.
        save(&path, &vec![4]).unwrap();
        fs::remove_file(&path).unwrap();
        assert_eq!(load::<Vec<u32>>(&path), [1]);
    }

    #[test]
    fn nothing_to_read_starts_empty() {
        let folder = TestFolder::new();
        assert!(load::<Vec<u32>>(&folder.0.join("none.json")).is_empty());
    }

    #[test]
    fn saver_groups_changes_and_flushes_on_exit() {
        let written = Arc::new(Mutex::new(Vec::new()));
        let log = written.clone();
        let saver = Saver::new(move |document| {
            log.lock().unwrap().push(document);
            true
        });
        for _ in 0..50 {
            saver.mark(Document::Games);
        }
        saver.mark(Document::Settings);
        assert!(written.lock().unwrap().is_empty());
        saver.finish();
        assert_eq!(
            *written.lock().unwrap(),
            [Document::Games, Document::Settings]
        );
    }

    #[test]
    fn what_could_not_be_saved_is_tried_again() {
        let tries = Arc::new(Mutex::new(0));
        let count = tries.clone();
        let saver = Saver::new(move |_| {
            let mut tries = count.lock().unwrap();
            *tries += 1;
            *tries == 2
        });
        saver.mark(Document::Games);
        let end = Instant::now() + Duration::from_secs(20);
        while *tries.lock().unwrap() < 2 && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
        saver.finish();
        assert_eq!(*tries.lock().unwrap(), 2);
    }

    #[test]
    fn what_could_not_be_saved_is_tried_once_more_at_the_end() {
        let tries = Arc::new(Mutex::new(0));
        let count = tries.clone();
        let saver = Saver::new(move |_| {
            *count.lock().unwrap() += 1;
            false
        });
        saver.mark(Document::Games);
        while *tries.lock().unwrap() < 1 {
            std::thread::sleep(Duration::from_millis(20));
        }
        saver.finish();
        assert_eq!(*tries.lock().unwrap(), 2);
    }
}
