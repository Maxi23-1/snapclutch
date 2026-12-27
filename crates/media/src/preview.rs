//! Light copies of videos that a web view cannot show, or cannot jump around in.

use crate::encoders::Control;
use crate::run::Unfinished;
use crate::video::{self, Look, Scaling, Way};
use crate::{Cancel, Ffmpeg, Info, MediaError, Result};
use snapclutch_core::{Codec, Effort};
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

/// Writes an H.264 copy with at most 720 lines and a key frame every half second, for the editor only. All
/// sounds are kept.
pub fn preview_copy(
    ffmpeg: &Ffmpeg,
    path: &Path,
    info: &Info,
    to: &Path,
    cancel: &Cancel,
    progress: &mut dyn FnMut(f32),
) -> Result<()> {
    let Some(video) = &info.video else {
        return Err(MediaError::Unsupported("it has no pictures".into()));
    };
    let look = Look::of(video, 720, 60);
    let file = Unfinished::next_to(to)?;
    let arguments = |way: Way| {
        let mut args = way.decoder(video);
        args.input(path, 0.0, None);
        args.pair("-map", format!("0:{}", video.stream))
            .add("-map 0:a?");
        args.pair("-vf", way.filters(video, &look));
        args.join(way.encoder(Effort::Fast, Control::Quality(60.0), look.fps()));
        // The last value counts, so these replace what the encoder asked for.
        args.pair("-g", ((look.fps() / 2.0).round() as u32).max(1).to_string());
        args.add("-bf 0 -c:a aac -b:a 128k -ac 2 -movflags +faststart -f mp4");
        args.path(&file.path);
        args
    };
    let ways = video::ways(ffmpeg, Codec::H264, video, &look, Scaling::Light);
    video::encode(ffmpeg, &ways, video, cancel, &arguments, &mut |at| {
        progress((at.at / info.duration.max(0.01)).clamp(0.0, 1.0) as f32);
        Ok(())
    })?;
    file.finish()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::VideoInfo;

    #[test]
    fn only_what_a_web_view_can_show_stays() {
        let info = |container: &str, codec: &str, pixels: &str, height, fps| Info {
            container: container.into(),
            duration: 10.0,
            video: Some(VideoInfo {
                codec: codec.into(),
                pixel_format: pixels.into(),
                bits: if pixels.contains("10") { 10 } else { 8 },
                width: height * 16 / 9,
                height,
                fps,
                ..Default::default()
            }),
            ..Default::default()
        };
        let mp4 = "mov,mp4,m4a,3gp,3g2,mj2";
        assert!(!needs_preview_copy(&info(
            mp4, "h264", "yuv420p", 1080, 60.0
        )));
        assert!(!needs_preview_copy(&info(
            "matroska,webm",
            "vp9",
            "yuv420p",
            1080,
            60.0
        )));
        assert!(needs_preview_copy(&info(
            "matroska,webm",
            "h264",
            "yuv420p",
            1080,
            60.0
        )));
        assert!(needs_preview_copy(&info(
            mp4, "h264", "yuv444p", 1080, 60.0
        )));
        assert!(needs_preview_copy(&info(
            mp4,
            "hevc",
            "yuv420p10le",
            1080,
            60.0
        )));
        assert!(needs_preview_copy(&info(
            mp4, "h264", "yuv420p", 2160, 60.0
        )));
        assert!(needs_preview_copy(&info(
            "avi", "h264", "yuv420p", 720, 30.0
        )));
        assert!(!needs_preview_copy(&Info::default()));
    }
}
