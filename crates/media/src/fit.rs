//! Makes a clip fit into a number of megabytes and look as good as it can.

use crate::{Cancel, Cut, Done, Ffmpeg, Result};
use serde::{Deserialize, Serialize};
use snapclutch_core::{Codec, Effort, ExportSettings};
use std::path::{Path, PathBuf};

/// What a finished video should be. The same as `Output` in `ui/src/lib/api.ts`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Output {
    /// Megabytes to fit into, or `None` for a quality.
    pub target_mb: Option<f32>,
    /// 0 to 100.
    pub quality: f32,
    pub codec: Codec,
    /// 0 keeps what the source or canvas has.
    pub height: u32,
    pub fps: u32,
    pub effort: Effort,
    /// Split into parts that each fit, after the user agreed.
    pub split: bool,
    /// `None` puts it into the library.
    pub path: Option<PathBuf>,
    pub copy: bool,
}

impl Default for Output {
    fn default() -> Self {
        Self {
            target_mb: None,
            quality: 100.0,
            codec: Codec::H264,
            height: 0,
            fps: 0,
            effort: Effort::Balanced,
            split: false,
            path: None,
            copy: false,
        }
    }
}

/// What fitting a size would mean, before anything is made. The same as in `ui/src/lib/api.ts`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FitPlan {
    /// The quality is at least the floor of the settings.
    pub fits: bool,
    pub target_bytes: u64,
    /// Smallest size that is still watchable.
    pub minimum_bytes: u64,
    /// How many parts would be needed to stay watchable.
    pub parts: u32,
    pub height: u32,
    pub fps: u32,
    /// Of the pictures, in kilobits per second.
    pub bitrate: u32,
    /// 0 to 100, as predicted.
    pub quality: f32,
}

/// Finds out how a cut would look in `target_mb`, without making it.
pub fn plan(
    ffmpeg: &Ffmpeg,
    cut: &Cut,
    target_mb: f32,
    settings: &ExportSettings,
    cancel: &Cancel,
) -> Result<FitPlan> {
    let _ = (ffmpeg, cut, target_mb, settings, cancel);
    todo!()
}

/// Writes a cut that is never larger than `output.target_mb`. With `output.split` it becomes as many files as
/// it needs, named `name 1.mp4`, `name 2.mp4` and so on. Without it, [`MediaError::CannotFit`](crate::MediaError)
/// comes back if it would look worse than `settings.floor`; a floor of 0 makes it anyway.
pub fn fit(
    ffmpeg: &Ffmpeg,
    cut: &Cut,
    output: &Output,
    settings: &ExportSettings,
    to: &Path,
    cancel: &Cancel,
    progress: &mut dyn FnMut(f32),
) -> Result<Vec<Done>> {
    let _ = (ffmpeg, cut, output, settings, to, cancel, progress);
    todo!()
}

/// A few short stretches of a longer video, in one file, one after the other.
#[derive(Clone, Debug, PartialEq)]
pub struct Samples {
    pub path: PathBuf,
    /// Seconds of the whole video that they stand for.
    pub duration: f64,
    /// Seconds where each stretch starts in the whole video. All are equally long.
    pub starts: Vec<f64>,
}

/// Where to take samples from a video of this length, and how long each one should be. The editor renders
/// these with [`Rate::Intermediate`](crate::Rate) for [`plan_samples`].
pub fn sample_places(duration: f64) -> (Vec<f64>, f64) {
    let _ = duration;
    todo!()
}

/// The same as [`plan`] for a video that does not exist yet, such as a project of the editor.
pub fn plan_samples(
    ffmpeg: &Ffmpeg,
    samples: &Samples,
    sounds: u32,
    target_mb: f32,
    settings: &ExportSettings,
    cancel: &Cancel,
) -> Result<FitPlan> {
    let _ = (ffmpeg, samples, sounds, target_mb, settings, cancel);
    todo!()
}
