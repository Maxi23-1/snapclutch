//! Everything that needs FFmpeg. It runs as a program of its own, so a broken file can never take the
//! recorder down, and nothing of it is in memory while it is not used.

use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

/// Where the programs are. `ffprobe` is not needed.
#[derive(Clone, Debug, PartialEq)]
pub struct Ffmpeg {
    pub path: PathBuf,
}

/// Ends long work from another thread.
#[derive(Clone, Debug, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum MediaError {
    /// FFmpeg is not on this computer yet.
    NeedsFfmpeg,
    Cancelled,
    /// The file cannot be read, or has nothing that is wanted.
    Unsupported(String),
    DiskFull,
    Other(String),
}
