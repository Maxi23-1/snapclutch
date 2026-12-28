//! Records games and sound with as little work as each system allows. `docs/ARCHITECTURE.md` has the rules.
//!
//! [`Recorder`] is the whole interface. Behind it is one backend per system.
// macOS and Linux leave scaling and some other work to the system or to another program.
#![cfg_attr(not(windows), allow(dead_code))]

mod cut;
#[cfg(any(target_os = "linux", test))]
mod linux;
#[cfg(any(target_os = "macos", test))]
mod macos;
mod pace;
mod sink;
mod size;
mod timeline;
#[cfg(any(not(windows), test))]
mod units;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
use linux as system;
#[cfg(target_os = "macos")]
use macos as system;
#[cfg(windows)]
use windows as system;

/// A recorder without a screen, for the tests.
#[cfg(target_os = "macos")]
#[doc(hidden)]
pub use macos::start_generated;

use snapclutch_core::{AudioRole, CaptureConfig, CaptureStats, EncoderInfo, Hardware};
use snapclutch_replay::SavedFile;
use std::{
    io,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq)]
pub enum CaptureError {
    /// The system does not let us record. The text names the permission.
    NotAllowed(String),
    /// No encoder of this computer works with these settings.
    NoEncoder(String),
    /// The window or monitor is gone.
    TargetGone,
    /// A program that this system needs is missing, such as `gpu-screen-recorder`.
    Missing(String),
    Other(String),
}

impl std::fmt::Display for CaptureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for CaptureError {}

/// What happens to a running recorder by itself.
#[derive(Clone, Debug, PartialEq)]
pub enum CaptureEvent {
    /// It stopped and will not come back by itself.
    Stopped(CaptureError),
    /// It goes on, but something is not as asked.
    Warning(String),
    /// The track for this sound is silent, such as when a microphone was unplugged, and this is why. `None` when
    /// it is recorded again. Told once for each change.
    Sound {
        role: AudioRole,
        name: String,
        problem: Option<String>,
    },
    /// A recording to a file ended by itself, for example because the disk is full, and this is why. Everything
    /// else goes on. `stop_recording` still finishes the file with what is in it.
    RecordingEnded(String),
}

/// A file that was just finished.
#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub path: PathBuf,
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
}

impl Saved {
    fn new(file: SavedFile, (width, height): (u32, u32)) -> Self {
        Self {
            path: file.path,
            duration: file.duration,
            width,
            height,
            bytes: file.bytes,
        }
    }
}

/// The end of a replay at one moment, which is not in a file yet. It holds on to memory, so do not keep it for long.
pub struct Snapshot {
    replay: snapclutch_replay::Snapshot,
    size: (u32, u32),
}

impl Snapshot {
    /// Blocks until the file is complete, so call it from a thread of its own. After a failure it can be tried again
    /// with another path.
    pub fn save(&self, path: &Path) -> io::Result<Saved> {
        Ok(Saved::new(self.replay.save(path)?, self.size))
    }
}

/// A running capture with its replay. Dropping it stops everything and gives all memory back.
pub trait Recorder: Send + Sync {
    /// The last `seconds`, or everything, up to now. No disk can make this slow. Fails without a replay.
    fn snapshot(&self, seconds: Option<f32>) -> Result<Snapshot, CaptureError>;
    /// Writes a snapshot of this moment.
    fn save_replay(&self, seconds: Option<f32>, path: &Path) -> Result<Saved, CaptureError> {
        let snapshot = self.snapshot(seconds)?;
        snapshot
            .save(path)
            .map_err(|error| CaptureError::Other(error.to_string()))
    }
    /// Ends the capture for good and gives back everything but the replay, of which snapshots can still be taken.
    /// Blocks until that is done. End a recording first.
    fn end_capture(&self);
    /// Also writes everything from now on to a file. The replay goes on.
    fn start_recording(&self, path: &Path) -> Result<(), CaptureError>;
    /// Leaves out what happens until it goes on. The file has no gap there and begins again with a key frame.
    fn pause_recording(&self, paused: bool) -> Result<(), CaptureError>;
    fn stop_recording(&self) -> Result<Saved, CaptureError>;
    /// Writes the current picture as PNG.
    fn screenshot(&self, path: &Path) -> Result<(), CaptureError>;
    fn mute(&self, role: AudioRole, muted: bool);
    fn stats(&self) -> CaptureStats;
}

pub type OnEvent = Box<dyn Fn(CaptureEvent) + Send + Sync>;

/// Starts recording. With `replay_seconds` 0 there is no replay, and next to nothing happens until
/// [`Recorder::start_recording`].
pub fn start(config: CaptureConfig, on_event: OnEvent) -> Result<Box<dyn Recorder>, CaptureError> {
    system::start(config, on_event)
}

/// Looks at the computer. Takes well under a second and does not test the encoders.
pub fn hardware(clips_folder: &Path) -> Hardware {
    system::hardware(clips_folder)
}

/// Encodes a short test with every encoder that the system lists. Takes a few seconds.
pub fn test_encoders() -> Vec<EncoderInfo> {
    system::test_encoders()
}
