//! From one video to another in one process.
//!
//! The graphics card decodes and encodes. If the size stays, the pictures never leave it. If the size changes,
//! they do, because the scalers of the cards are poor: on recordings of games they cost 3 to 13 points of VMAF
//! compared with Lanczos on the processor, and since the encoder is what takes the time, the result is not even
//! ready earlier.

use crate::encoders::{self, Control, Encoder};
use crate::run::{self, Args, Progress};
use crate::{Cancel, Ffmpeg, MediaError, Result, VideoInfo};
use snapclutch_core::{Codec, Effort, EncoderKind};
use std::collections::HashSet;
use std::sync::{Mutex, PoisonError};

/// Where the pictures are between the decoder and the encoder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Route {
    /// They never leave the graphics card.
    Card,
    Memory,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Way {
    pub encoder: Encoder,
    pub route: Route,
    /// The card that decodes. FFmpeg does without it by itself if it cannot.
    decoder: Option<EncoderKind>,
}

/// What matters when the size changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scaling {
    /// The processor stays free.
    Light,
    Sharp,
}

/// What the pictures should be like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Look {
    pub width: u32,
    pub height: u32,
    /// Pictures per second.
    pub rate: (u32, u32),
}

impl Look {
    /// `lines` is the shorter side, as in 720p, and `fps` the highest rate. 0 keeps what the source has, and
    /// nothing is ever made larger.
    pub fn of(video: &VideoInfo, lines: u32, fps: u32) -> Self {
        let short = video.width.min(video.height).max(1);
        let scale = match lines {
            1.. if lines < short => f64::from(lines) / f64::from(short),
            _ => 1.0,
        };
        let even = |side: u32| {
            let scaled = (f64::from(side) * scale / 2.0).round() as u32 * 2;
            // Rounding up would add a line that is not there.
            scaled.min(side / 2 * 2).max(2)
        };
        let rate = match fps {
            1.. if f64::from(fps) < video.fps - 0.5 => slower(video.rate, fps),
            _ => video.rate,
        };
        Self {
            width: even(video.width),
            height: even(video.height),
            rate,
        }
    }

    pub fn fps(&self) -> f64 {
        f64::from(self.rate.0) / f64::from(self.rate.1)
    }

    /// The shorter side.
    pub fn lines(&self) -> u32 {
        self.width.min(self.height)
    }
}

/// Leaves out every second or third picture if that gives the wanted rate, so that movement stays even.
fn slower(rate: (u32, u32), fps: u32) -> (u32, u32) {
    let source = f64::from(rate.0) / f64::from(rate.1);
    let step = (source / f64::from(fps)).round() as u32;
    let even = source / f64::from(step.max(1));
    if (even - f64::from(fps)).abs() < 0.5 {
        (rate.0, rate.1 * step)
    } else {
        (fps, 1)
    }
}

/// Kinds of decoding on the card that failed since the program started.
static FAILED: Mutex<Option<HashSet<(EncoderKind, String)>>> = Mutex::new(None);

fn card_failed(way: Way, video: &VideoInfo, now: bool) -> bool {
    let mut failed = FAILED.lock().unwrap_or_else(PoisonError::into_inner);
    let failed = failed.get_or_insert_with(HashSet::new);
    let key = (
        way.encoder.kind,
        format!("{} {}", video.codec, video.pixel_format),
    );
    if now {
        failed.insert(key);
        return true;
    }
    failed.contains(&key)
}

/// All ways to encode this video, best first. The last one always exists.
pub(crate) fn ways(
    ffmpeg: &Ffmpeg,
    codec: Codec,
    video: &VideoInfo,
    look: &Look,
    scaling: Scaling,
) -> Vec<Way> {
    let mut encoders = encoders::working(ffmpeg, codec);
    if encoders.is_empty() {
        // Nothing here makes this codec. H.264 plays everywhere, so it is no loss except in size.
        encoders = encoders::working(ffmpeg, Codec::H264);
    }
    if !encoders.contains(&Encoder::X264) {
        encoders.push(Encoder::X264);
    }
    let decoder = encoders
        .iter()
        .map(|encoder| encoder.kind)
        .find(|kind| *kind != EncoderKind::Software);
    let same = (look.width, look.height) == (video.width, video.height);
    let mut ways = Vec::new();
    for encoder in encoders {
        let way = |route| Way {
            encoder,
            route,
            decoder,
        };
        let stays = on_card(encoder.kind, video) && (same || scaling == Scaling::Light);
        if stays && !card_failed(way(Route::Card), video, false) {
            ways.push(way(Route::Card));
        }
        ways.push(way(Route::Memory));
    }
    ways
}

/// Whether the card can take the pictures from the decoder to the encoder without help.
fn on_card(kind: EncoderKind, video: &VideoInfo) -> bool {
    let decodes = matches!(video.codec.as_str(), "h264" | "hevc" | "av1" | "vp9");
    let simple = video.rotation == 0 && !video.hdr && video.pixel_format.contains("420");
    kind != EncoderKind::Software && decodes && simple && !video.pixel_format.starts_with("yuva")
}

/// Decodes on the card and brings the pictures to normal memory. FFmpeg does without it by itself if it cannot.
pub(crate) fn card_decoder(kind: EncoderKind) -> &'static str {
    match kind {
        EncoderKind::Nvenc => "-hwaccel cuda",
        EncoderKind::Amf => "-hwaccel d3d11va",
        EncoderKind::QuickSync if cfg!(windows) => "-hwaccel d3d11va",
        EncoderKind::VideoToolbox => "-hwaccel videotoolbox",
        EncoderKind::QuickSync | EncoderKind::Vaapi => "-hwaccel vaapi",
        EncoderKind::Software | EncoderKind::Vulkan => "",
    }
}

impl Way {
    /// Goes before the input.
    pub fn decoder(self, video: &VideoInfo) -> Args {
        let mut args = self.encoder.device();
        if self.route == Route::Memory {
            if let Some(kind) = self.decoder {
                args.add(card_decoder(kind));
            }
            return args;
        }
        match self.encoder.kind {
            EncoderKind::Nvenc => {
                args.add("-hwaccel cuda -hwaccel_output_format cuda");
            }
            EncoderKind::Amf => {
                args.add("-hwaccel d3d11va -hwaccel_output_format d3d11");
            }
            EncoderKind::QuickSync => {
                args.add("-hwaccel qsv -hwaccel_output_format qsv");
                args.pair("-c:v", format!("{}_qsv", video.codec));
            }
            EncoderKind::VideoToolbox => {
                args.add("-hwaccel videotoolbox -hwaccel_output_format videotoolbox_vld");
            }
            EncoderKind::Vaapi => {
                args.add("-hwaccel vaapi -hwaccel_device va -hwaccel_output_format vaapi");
            }
            EncoderKind::Software | EncoderKind::Vulkan => {}
        }
        args
    }

    /// Changes the pictures into what the encoder should get.
    pub fn filters(self, video: &VideoInfo, look: &Look) -> String {
        let mut filters = Vec::new();
        if video.guess_bt709 {
            // Said aloud, because players guess differently once the picture is small.
            let name = "bt709";
            filters.push(format!(
                "setparams=colorspace={name}:color_primaries={name}:color_trc={name}"
            ));
        }
        if look.rate != video.rate {
            filters.push(format!("fps={}/{}", look.rate.0, look.rate.1));
        }
        let (width, height) = (look.width, look.height);
        let same = (width, height) == (video.width, video.height);
        if self.route == Route::Memory {
            if video.hdr {
                filters.push(format!(
                    "scale={width}:{height}:flags=lanczos:out_color_matrix=bt709:out_primaries=bt709:out_transfer=bt709:out_range=tv"
                ));
            } else if !same {
                filters.push(format!("scale={width}:{height}:flags=lanczos"));
            }
            filters.push("setsar=1".into());
            filters.push(format!(
                "format={}{}",
                self.encoder.memory_format(),
                self.encoder.upload()
            ));
            return filters.join(",");
        }
        // Pictures with more than 8 bits have to change, even if the size stays.
        if !same || video.bits > 8 {
            filters.push(match self.encoder.kind {
                EncoderKind::Nvenc => {
                    format!("scale_cuda={width}:{height}:interp_algo=lanczos:format=nv12")
                }
                EncoderKind::Amf => format!("scale_d3d11={width}:{height}:format=nv12"),
                EncoderKind::QuickSync => {
                    format!("scale_qsv=w={width}:h={height}:format=nv12:mode=hq")
                }
                EncoderKind::VideoToolbox => format!("scale_vt=w={width}:h={height}"),
                _ => format!("scale_vaapi=w={width}:h={height}:format=nv12:mode=hq"),
            });
        }
        if filters.is_empty() {
            filters.push("null".into());
        }
        filters.join(",")
    }

    /// The encoder and what it should do.
    pub fn encoder(self, effort: Effort, control: Control, fps: f64) -> Args {
        let mut args = Args::new();
        args.pair("-c:v", self.encoder.name().unwrap_or("libx264"));
        args.join(self.encoder.options(effort, control, fps));
        args
    }
}

/// Runs a conversion in the first way that works.
pub(crate) fn encode(
    ffmpeg: &Ffmpeg,
    ways: &[Way],
    video: &VideoInfo,
    cancel: &Cancel,
    arguments: &dyn Fn(Way) -> Args,
    on_progress: &mut dyn FnMut(Progress) -> Result<()>,
) -> Result<Way> {
    let mut last = MediaError::Other("there is no encoder".into());
    for &way in ways {
        match run::convert(ffmpeg, &arguments(way), cancel, on_progress) {
            Ok(_) => return Ok(way),
            Err(
                error @ (MediaError::Cancelled | MediaError::DiskFull | MediaError::NeedsFfmpeg),
            ) => return Err(error),
            Err(error) => last = error,
        }
        if way.route == Route::Card {
            card_failed(way, video, true);
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(width: u32, height: u32, fps: f64) -> VideoInfo {
        let rate = crate::probe::exact_rate(fps);
        VideoInfo {
            codec: "h264".into(),
            pixel_format: "yuv420p".into(),
            bits: 8,
            width,
            height,
            rate,
            fps: f64::from(rate.0) / f64::from(rate.1),
            ..Default::default()
        }
    }

    #[test]
    fn sizes_are_even_and_never_larger() {
        let look = |width, height, lines| {
            let look = Look::of(&video(width, height, 60.0), lines, 0);
            (look.width, look.height)
        };
        assert_eq!(look(1920, 1080, 720), (1280, 720));
        assert_eq!(look(1080, 1920, 720), (720, 1280));
        assert_eq!(look(1920, 1080, 1440), (1920, 1080));
        assert_eq!(look(1367, 769, 0), (1366, 768));
        assert_eq!(look(3440, 1440, 480), (1146, 480));
        assert_eq!(look(1, 1, 0), (2, 2));
    }

    #[test]
    fn pictures_are_left_out_evenly() {
        let rate = |fps, wanted| Look::of(&video(640, 360, fps), 0, wanted).rate;
        assert_eq!(rate(60.0, 30), (60, 2));
        assert_eq!(rate(59.94, 30), (60000, 2002));
        assert_eq!(rate(144.0, 60), (60, 1));
        assert_eq!(rate(144.0, 72), (144, 2));
        assert_eq!(rate(30.0, 60), (30, 1));
        assert_eq!(rate(29.97, 30), (30000, 1001));
    }

    #[test]
    fn hdr_and_turned_videos_go_through_memory() {
        let mut turned = video(1080, 1920, 30.0);
        assert!(on_card(EncoderKind::Nvenc, &turned));
        assert!(!on_card(EncoderKind::Software, &turned));
        turned.rotation = 90;
        assert!(!on_card(EncoderKind::Nvenc, &turned));
    }
}
