//! Light copies of videos that a web view cannot show, or cannot jump around in.

use crate::{Cancel, Ffmpeg, Info, Result};
use std::path::Path;

/// Whether the editor should show a lighter copy instead of the file itself.
pub fn needs_preview_copy(info: &Info) -> bool {
    let Some(video) = &info.video else {
        return false;
    };
    if info.still {
        return false;
    }
    let container = ["mp4", "webm"]
        .iter()
        .any(|name| info.container.contains(name));
    // `matroska,webm` is one reader for both, and web views refuse most Matroska files.
    let container = container && (info.container != "matroska,webm" || video.codec != "h264");
    let codec = match video.codec.as_str() {
        "h264" => {
            video.bits == 8
                && video.pixel_format.starts_with("yuv")
                && !video.pixel_format.contains("444")
        }
        "vp8" | "vp9" | "av1" => video.bits == 8,
        // It depends on the system and on the graphics card.
        _ => false,
    };
    let light = video.width.min(video.height) <= 1440 && video.fps <= 61.0;
    !(container && codec && light)
}

/// Writes an H.264 copy with at most 720 lines and a key frame every half second, for the editor only.
pub fn preview_copy(
    ffmpeg: &Ffmpeg,
    path: &Path,
    info: &Info,
    to: &Path,
    cancel: &Cancel,
    progress: &mut dyn FnMut(f32),
) -> Result<()> {
    let _ = (ffmpeg, path, info, to, cancel, progress);
    todo!()
}
