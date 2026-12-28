//! Unfinished files next to the videos that FFmpeg was making when the computer or the app ended.

use crate::{app::App, store, util::aside};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

/// Folders in folders. Clips are one or two deep.
const DEEPEST: usize = 4;

/// The process that made a file with such a name: `.snapclutch-<process>-<number>.mp4` next to a video, and
/// `snapclutch-<what>-<process>-<number>.mp4` in the folder for temporary files.
fn maker(name: &str) -> Option<u32> {
    let name = name.strip_prefix('.').unwrap_or(name);
    let (name, _) = name.strip_prefix("snapclutch-")?.rsplit_once('.')?;
    let (rest, number) = name.rsplit_once('-')?;
    number.parse::<u32>().ok()?;
    rest.rsplit('-').next()?.parse().ok()
}

/// Another Snapclutch, such as the portable one, may be at work in the same folder.
#[cfg(windows)]
fn is_running(process: u32) -> bool {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, GetLastError, ERROR_INVALID_PARAMETER, STILL_ACTIVE},
        System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
    };
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
        if handle.is_null() {
            return GetLastError() != ERROR_INVALID_PARAMETER;
        }
        let mut code = 0;
        let known = GetExitCodeProcess(handle, &mut code) != 0;
        CloseHandle(handle);
        !known || code == STILL_ACTIVE as u32
    }
}

#[cfg(not(windows))]
fn is_running(process: u32) -> bool {
    let known = unsafe { libc::kill(process as i32, 0) } == 0;
    known || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

fn clear(folder: &Path, depth: usize, is_running: &impl Fn(u32) -> bool) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let (name, Ok(kind)) = (entry.file_name(), entry.file_type()) else {
            continue;
        };
        let name = name.to_string_lossy();
        if kind.is_dir() {
            if depth > 0 && !name.starts_with('.') {
                clear(&entry.path(), depth - 1, is_running);
            }
        } else if kind.is_file() && maker(&name).is_some_and(|process| !is_running(process)) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Adds a folder to the list, unless it is on it.
fn note(list: &Path, folder: &Path) {
    let mut folders: Vec<PathBuf> = store::find(list).unwrap_or_default();
    if !folders.iter().any(|known| known == folder) {
        folders.push(folder.to_owned());
        if let Err(error) = store::save(list, &folders) {
            eprintln!("a crash may leave half a video behind: {error}");
        }
    }
}

impl App {
    fn places(&self) -> PathBuf {
        self.paths.root.join("places.json")
    }

    /// Remembers a folder that the user chose for a video, to look there after a crash.
    pub fn note_place(&self, folder: &Path) {
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        note(&self.places(), folder);
    }

    /// For the start. On a thread of its own, because disks may sleep.
    pub fn clear_leftovers(&self) {
        let list = self.places();
        let places: Vec<PathBuf> = store::find(&list).unwrap_or_default();
        // Those of disks that are away are looked at the next time.
        let (here, away): (Vec<_>, Vec<_>) = places.into_iter().partition(|folder| folder.is_dir());
        if !here.is_empty() {
            let _ = store::save(&list, &away);
        }
        let clips = self.clips_folder();
        let own = [self.paths.previews(), std::env::temp_dir()];
        let handle = self.handle.clone();
        aside("leftovers", move || {
            clear(&clips, DEEPEST, &is_running);
            here.iter()
                .chain(&own)
                .for_each(|folder| clear(folder, 0, &is_running));
            crate::app::with(&handle, App::clear_downloads);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::TestFolder;

    #[test]
    fn only_files_of_ended_processes_go() {
        let folder = TestFolder::new();
        let deep = folder.0.join("Portal 2");
        let trash = folder.0.join(".trash");
        for folder in [&deep, &trash] {
            fs::create_dir(folder).unwrap();
        }
        let gone = [
            folder.0.join(".snapclutch-11-0.mp4"),
            deep.join(".snapclutch-11-12.mkv"),
            folder.0.join("snapclutch-joined-11-3.mp4"),
        ];
        let stays = [
            folder.0.join(".snapclutch-22-0.mp4"),
            folder.0.join("snapclutch-1.mp4"),
            folder.0.join("snapclutch-best-of.mp4"),
            folder.0.join("clip-11-0.mp4"),
            trash.join(".snapclutch-11-0.mp4"),
        ];
        for file in gone.iter().chain(&stays) {
            fs::write(file, "x").unwrap();
        }
        clear(&folder.0, DEEPEST, &|process| process == 22);
        assert!(gone.iter().all(|file| !file.exists()));
        assert!(stays.iter().all(|file| file.exists()));
    }

    #[test]
    fn this_process_runs() {
        assert!(is_running(std::process::id()));
        // Windows only gives numbers that can be divided by four.
        #[cfg(windows)]
        assert!(!is_running(3));
    }

    #[test]
    fn places_are_noted_once() {
        let folder = TestFolder::new();
        let list = folder.0.join("places.json");
        for place in ["a", "b", "a"] {
            note(&list, Path::new(place));
        }
        let noted: Vec<PathBuf> = store::find(&list).unwrap();
        assert_eq!(noted, [Path::new("a"), Path::new("b")]);
    }
}
