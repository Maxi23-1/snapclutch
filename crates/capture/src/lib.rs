//! Records games and sound with as little work as each system allows. `docs/ARCHITECTURE.md` has the rules.
//!
//! [`Recorder`] is the whole interface. Behind it is one backend per system.

use snapclutch_core::{CaptureConfig, CaptureStats, EncoderInfo, Hardware};
use std::path::{Path, PathBuf};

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
    /// It goes on, but something is not as asked, such as a microphone that was unplugged.
    Warning(String),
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

/// A running capture with its replay. Dropping it stops everything and gives all memory back.
pub trait Recorder: Send + Sync {
    /// Writes the last `seconds`, or everything, without disturbing the capture. Blocks until the file is
    /// complete, so call it from a thread of its own.
    fn save_replay(&self, seconds: Option<f32>, path: &Path) -> Result<Saved, CaptureError>;
    /// Also writes everything from now on to a file. The replay goes on.
    fn start_recording(&self, path: &Path) -> Result<(), CaptureError>;
    fn stop_recording(&self) -> Result<Saved, CaptureError>;
    /// Writes the current picture as PNG.
    fn screenshot(&self, path: &Path) -> Result<(), CaptureError>;
    fn mute(&self, role: snapclutch_core::AudioRole, muted: bool);
    fn stats(&self) -> CaptureStats;
}

pub type OnEvent = Box<dyn Fn(CaptureEvent) + Send + Sync>;

/// Starts recording.
pub fn start(config: CaptureConfig, on_event: OnEvent) -> Result<Box<dyn Recorder>, CaptureError> {
    let _ = (config, on_event);
    Err(CaptureError::Other("not built yet".into()))
}

/// Looks at the computer. Takes well under a second and does not test the encoders.
pub fn hardware(clips_folder: &Path) -> Hardware {
    let _ = clips_folder;
    Hardware::default()
}

/// Encodes a short test with every encoder that the system lists. Takes a few seconds.
pub fn test_encoders() -> Vec<EncoderInfo> {
    Vec::new()
}
