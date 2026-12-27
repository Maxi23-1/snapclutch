//! macOS and Linux: the systems do not tell which program is in front without a permission that is
//! worth more than this, so the list of processes is read every few seconds.

use super::{
    judge::{Clues, Front, Verdict},
    list::{self, Program},
    stores,
};
use crate::app::{self, App};
use std::{
    path::{Path, PathBuf},
    sync::{
        mpsc::{channel, RecvTimeoutError, Sender},
        Mutex,
    },
    time::Duration,
};
use tauri::AppHandle;

const LOOK_EVERY: Duration = Duration::from_secs(5);

/// Dropping it ends the thread.
pub struct Watcher(Mutex<Sender<()>>);

impl Watcher {
    pub fn start(handle: AppHandle) -> Option<Self> {
        let (again, inbox) = channel();
        crate::util::aside("games", move || {
            let mut running: Option<Front> = None;
            loop {
                running = look(&handle, running);
                match inbox.recv_timeout(LOOK_EVERY) {
                    Err(RecvTimeoutError::Disconnected) => return,
                    Ok(()) | Err(RecvTimeoutError::Timeout) => {}
                }
            }
        });
        Some(Self(Mutex::new(again)))
    }

    pub fn judge_again(&self) {
        let _ = crate::util::lock(&self.0).send(());
    }
}

fn look(handle: &AppHandle, running: Option<Front>) -> Option<Front> {
    let game = |front: &Front| app::with(handle, |app: &App| app.judge(front, &System));
    if let Some(front) = &running {
        let still_there = program_of(front.process).is_some_and(|path| path == front.path);
        if still_there && matches!(game(front), Verdict::Game { .. }) {
            return running;
        }
        app::with(handle, App::game_ended);
    }
    for (process, path) in processes() {
        // Only what is certain, because nothing here says whether it has a window.
        let program = Program::new(&path, "");
        if list::find(&program).is_none() && stores::folder_of(&path).is_none() {
            continue;
        }
        let front = Front {
            process,
            path,
            cover: super::judge::Cover::Large,
            ..Front::default()
        };
        if let Verdict::Game { id, name } = game(&front) {
            app::with(handle, |app| app.game_in_front(id, name, &front));
            return Some(front);
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn processes() -> Vec<(u32, PathBuf)> {
    let ids = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    ids.filter_map(|entry| {
        let id: u32 = entry.file_name().to_str()?.parse().ok()?;
        Some((id, program_of(id)?))
    })
    .collect()
}

/// Games for Windows run inside of Wine, which has their path as its first argument.
#[cfg(target_os = "linux")]
fn program_of(process: u32) -> Option<PathBuf> {
    let line = std::fs::read(format!("/proc/{process}/cmdline")).ok()?;
    let first = String::from_utf8_lossy(line.split(|byte| *byte == 0).next()?).into_owned();
    if first.to_lowercase().ends_with(".exe") {
        return Some(first.replace('\\', "/").into());
    }
    std::fs::read_link(format!("/proc/{process}/exe")).ok()
}

#[cfg(target_os = "macos")]
fn processes() -> Vec<(u32, PathBuf)> {
    let mut ids = vec![0i32; 4096];
    let bytes = (ids.len() * size_of::<i32>()) as i32;
    let count = unsafe { libc::proc_listallpids(ids.as_mut_ptr().cast(), bytes) };
    ids.truncate(count.max(0) as usize);
    ids.into_iter()
        .filter_map(|id| Some((id as u32, program_of(id as u32)?)))
        .collect()
}

#[cfg(target_os = "macos")]
fn program_of(process: u32) -> Option<PathBuf> {
    let mut path = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    let length =
        unsafe { libc::proc_pidpath(process as i32, path.as_mut_ptr().cast(), path.len() as u32) };
    path.truncate(length.max(0) as usize);
    (length > 0).then(|| PathBuf::from(String::from_utf8_lossy(&path).into_owned()))
}

pub struct System;

impl Clues for System {
    fn draws(&self, _: &Front) -> bool {
        false
    }

    fn product(&self, _: &Front) -> Option<String> {
        None
    }
}

pub fn open_programs() -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = processes().into_iter().map(|(_, path)| path).collect();
    // What belongs to the system is of no interest here.
    found.retain(|path| {
        !["/usr", "/System", "/sbin", "/bin", "/lib"]
            .iter()
            .any(|own| path.starts_with(own))
    });
    found.sort();
    found.dedup();
    found
}

/// Programs have no icon in their file here.
pub fn icon(_: &Path) -> Option<Vec<u8>> {
    None
}

pub fn description(_: &Path) -> Option<String> {
    None
}
