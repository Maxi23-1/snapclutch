//! Everything that needs FFmpeg. It runs as a program of its own, so a broken file can never take the
//! recorder down, and nothing of it is in memory while it is not used.
//!
//! All of this blocks, so call it from a thread of its own. Work that takes long can be ended with a
//! [`Cancel`] and tells how far it is, from 0 to 1, through a closure on the calling thread. Unfinished
//! files never appear under their final name.

mod encoders;
pub mod fit;
mod frames;
mod leash;
mod pictures;
mod preview;
mod probe;
mod run;
mod sound;
mod trim;
mod video;

pub use encoders::{best_encoder, forget_encoders, remember_encoders_in, test_encoders};
pub use fit::{FitPlan, Output};
pub use frames::{Encode, EncodeSettings, Frames, FramesSettings, Pixels, Rate, Sound};
pub use pictures::{convert_picture, save_picture, strip, thumbnail};
pub use preview::{needs_preview_copy, preview_copy};
pub use probe::{probe, Info, SoundInfo, VideoInfo};
pub use sound::{extract_sound, separate_sound};
pub use trim::{trim, Cut, Done, Mix};

use std::fmt;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

pub type Result<T> = std::result::Result<T, MediaError>;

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
    /// Even the best version would look worse than the user accepts. The plan says what would be needed.
    CannotFit(FitPlan),
    DiskFull,
    Other(String),
}

impl fmt::Display for MediaError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::NeedsFfmpeg => f.write_str("FFmpeg is missing"),
            Self::Cancelled => f.write_str("cancelled"),
            Self::Unsupported(detail) => write!(f, "this file cannot be used: {detail}"),
            Self::CannotFit(plan) => write!(
                f,
                "it would need {:.1} MB, or {} parts",
                plan.minimum_bytes as f64 / 1e6,
                plan.parts
            ),
            Self::DiskFull => f.write_str("the disk is full"),
            Self::Other(detail) => f.write_str(detail),
        }
    }
}

impl std::error::Error for MediaError {}
