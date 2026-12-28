//! The programs that are measured.

mod manual;
mod obs;
mod snapclutch;

pub use manual::Manual;

use crate::{
    game::Ready,
    meter::Program,
    results::{Plan, Recorder},
};
use std::{
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

/// Everything a recorder may need to know.
pub struct Setting {
    pub plan: Plan,
    /// For everything that is made on the way. Nothing outside of it is changed.
    pub folder: PathBuf,
    pub obs: PathBuf,
    /// The Snapclutch to measure.
    pub app: PathBuf,
    /// The example `record` of `crates/capture`.
    pub core: PathBuf,
}

/// A recorder that the bench starts and stops by itself.
pub trait Automatic {
    fn about(&self) -> Recorder;
    /// Once, before anything is measured.
    fn prepare(&mut self) -> Result<(), String>;
    /// Returns when it records. The process and its children are what is measured.
    fn start(&mut self, game: &Ready) -> Result<u32, String>;
    /// Saves the replay and returns when the file is complete.
    fn save(&mut self) -> Result<PathBuf, String>;
    /// Ends it. Also called after an error.
    fn stop(&mut self);
}

pub const AUTOMATIC: [&str; 4] = ["snapclutch", "snapclutch-core", "obs", "obs-light"];

pub fn automatic(key: &str, setting: &Setting) -> Option<Box<dyn Automatic>> {
    Some(match key {
        "snapclutch" => Box::new(snapclutch::App::new(setting)),
        "snapclutch-core" => Box::new(snapclutch::Core::new(setting)),
        "obs" => Box::new(obs::Obs::new(setting, false)),
        "obs-light" => Box::new(obs::Obs::new(setting, true)),
        _ => return None,
    })
}

/// Everybody whose processes are counted by name. Programs that the bench started itself are known by their number.
pub fn programs() -> Vec<Program> {
    manual::ALL.iter().map(|one| one.program).collect()
}

/// A program without a window of its own and without anybody listening to it.
fn quiet(program: &Path) -> Command {
    const NO_WINDOW: u32 = 0x0800_0000;
    let mut command = Command::new(program);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(NO_WINDOW);
    command
}

/// Asks until there is an answer.
fn wait_for<T>(what: &str, seconds: f64, mut ask: impl FnMut() -> Option<T>) -> Result<T, String> {
    let until = Instant::now() + Duration::from_secs_f64(seconds);
    loop {
        if let Some(answer) = ask() {
            return Ok(answer);
        }
        if Instant::now() > until {
            return Err(format!("{what} did not happen within {seconds} seconds"));
        }
        sleep(Duration::from_millis(50));
    }
}

/// Lets it end by itself, and ends it if it does not. Only for programs that the bench started.
fn end(child: &mut Child, seconds: f64) {
    let gone = wait_for("the end", seconds, || child.try_wait().ok().flatten());
    if gone.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// All videos in a folder and the folders in it.
pub fn videos(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let ending = path
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            if path.is_dir() {
                folders.push(path);
            } else if ["mp4", "mkv", "mov"].contains(&ending.as_str()) {
                found.push(path);
            }
        }
    }
    found
}

/// Waits for a video that was not there `before`, until nobody writes to it any more.
fn new_video(folder: &Path, before: &[PathBuf], seconds: f64) -> Result<PathBuf, String> {
    wait_for("a new clip", seconds, || {
        let path = videos(folder)
            .into_iter()
            .find(|path| !before.contains(path))?;
        // Opening it for writing works only when it is complete.
        let writable = std::fs::OpenOptions::new().append(true).open(&path);
        let size = writable.ok()?.metadata().ok()?.len();
        sleep(Duration::from_millis(60));
        (size > 0 && path.metadata().ok()?.len() == size).then_some(path)
    })
}

/// The version that a program says about itself.
fn version(program: &Path) -> String {
    let script = "(Get-Item -LiteralPath $env:PROGRAM).VersionInfo.ProductVersion";
    let mut command = quiet(Path::new("powershell"));
    command
        .args(["-NoProfile", "-Command", script])
        .env("PROGRAM", program);
    let output = command.stdout(Stdio::piped()).output();
    let text = output.map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned());
    text.ok()
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| "unknown".into())
}
