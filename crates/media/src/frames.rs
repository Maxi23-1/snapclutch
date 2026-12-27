//! Pictures in and out of FFmpeg, for the renderer of the editor.

use crate::{Cancel, Done, Ffmpeg, Result};
use snapclutch_core::{Codec, Effort};
use std::path::{Path, PathBuf};

/// How a picture lies in memory, without gaps between the lines.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pixels {
    /// Four bytes for each pixel, with alpha that is not multiplied in.
    #[default]
    Rgba,
    /// A plane of brightness and then one of colors at half the size. BT.709, limited range. A third of the
    /// size of `Rgba`, so prefer it for videos.
    Nv12,
}

impl Pixels {
    pub fn bytes(self, width: u32, height: u32) -> usize {
        let pixels = width as usize * height as usize;
        match self {
            Self::Rgba => pixels * 4,
            Self::Nv12 => pixels + 2 * width.div_ceil(2) as usize * height.div_ceil(2) as usize,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FramesSettings {
    /// Seconds in the file where the first picture is taken.
    pub from: f64,
    /// The picture is scaled to exactly this. For `Nv12` both must be even.
    pub width: u32,
    pub height: u32,
    /// Pictures per second to give. They are repeated or left out to match the time.
    pub fps: f64,
    pub pixels: Pixels,
}

/// Reads a video from one place on. Going back or jumping means opening it again.
pub struct Frames {}

impl Frames {
    pub fn open(
        ffmpeg: &Ffmpeg,
        path: &Path,
        settings: FramesSettings,
        cancel: &Cancel,
    ) -> Result<Self> {
        let _ = (ffmpeg, path, settings, cancel);
        todo!()
    }

    /// Puts the next picture into `picture`, which is made as large as needed. `false` after the last one.
    pub fn next(&mut self, picture: &mut Vec<u8>) -> Result<bool> {
        let _ = picture;
        todo!()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rate {
    /// 0 to 100. 75 looks the same as the source to most people.
    Quality(f32),
    /// Kilobits per second.
    Bitrate(u32),
    /// Large and nearly without loss, made fast. For a file that [`fit`](crate::fit::fit) shrinks afterwards.
    Intermediate,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EncodeSettings {
    /// Of the pictures that come in. Odd sizes lose one line or column.
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub pixels: Pixels,
    pub codec: Codec,
    pub effort: Effort,
    pub rate: Rate,
}

/// Where the sound of an encoded video comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum Sound {
    None,
    /// All audio streams of a file.
    File(PathBuf),
    /// Stereo at 48 kHz through [`Encode::sound`], before, between or after the pictures.
    Stream,
}

/// Makes an MP4 out of pictures and sound. Dropping it before `finish` leaves nothing behind.
pub struct Encode {}

impl Encode {
    pub fn start(
        ffmpeg: &Ffmpeg,
        settings: &EncodeSettings,
        sound: Sound,
        to: &Path,
        cancel: &Cancel,
    ) -> Result<Self> {
        let _ = (ffmpeg, settings, sound, to, cancel);
        todo!()
    }

    /// Takes the next picture.
    pub fn frame(&mut self, picture: &[u8]) -> Result<()> {
        let _ = picture;
        todo!()
    }

    /// Takes the next samples, left and right in turn.
    pub fn sound(&mut self, samples: &[f32]) -> Result<()> {
        let _ = samples;
        todo!()
    }

    pub fn finish(self) -> Result<Done> {
        todo!()
    }
}
