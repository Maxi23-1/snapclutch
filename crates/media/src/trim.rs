//! Clips that were only trimmed, without the editor.

use crate::{Cancel, Ffmpeg, Info, Output, Result};
use snapclutch_core::{Codec, EncoderKind};
use std::path::{Path, PathBuf};

/// How loud one audio stream of the file goes into the result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mix {
    /// Counts among the audio streams, as in `TrackInfo::index`.
    pub stream: u32,
    /// 1.0 is unchanged.
    pub volume: f32,
}

/// A stretch of a file, and what is heard in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    pub path: PathBuf,
    /// Seconds.
    pub from: f64,
    pub to: f64,
    pub sounds: Vec<Mix>,
    /// Keep every sound as a track of its own behind the mix.
    pub separate: bool,
    /// Copied packets have to start at a key frame. The pictures before `from` are then in the file, marked so
    /// that players do not show them. With this the file never holds anything outside of the cut, which takes
    /// longer because it is encoded again.
    pub exact: bool,
}

impl Cut {
    /// All of a file with all of its sounds.
    pub fn whole(path: &Path, info: &Info) -> Self {
        Self {
            path: path.to_owned(),
            from: 0.0,
            to: info.duration,
            sounds: info
                .sounds
                .iter()
                .map(|sound| Mix {
                    stream: sound.stream,
                    volume: 1.0,
                })
                .collect(),
            separate: false,
            exact: false,
        }
    }

    pub fn length(&self) -> f64 {
        (self.to - self.from).max(0.0)
    }
}

/// What came out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Done {
    pub path: PathBuf,
    pub bytes: u64,
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub codec: Codec,
    /// `None` if the pictures were copied.
    pub encoder: Option<EncoderKind>,
    /// 0 to 100, measured on the result, if it was measured.
    pub quality: Option<f32>,
}

/// Writes a cut to `to` without a limit for its size. `output.quality` 100 copies the pictures if size, frame
/// rate and codec stay the same. `target_mb`, `split`, `path` and `copy` of `output` are not used here.
pub fn trim(
    ffmpeg: &Ffmpeg,
    cut: &Cut,
    output: &Output,
    to: &Path,
    cancel: &Cancel,
    progress: &mut dyn FnMut(f32),
) -> Result<Done> {
    let _ = (ffmpeg, cut, output, to, cancel, progress);
    todo!()
}
