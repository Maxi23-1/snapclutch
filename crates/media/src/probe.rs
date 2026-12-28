//! Finds out what is in a file. It reads what `ffmpeg -i` says, so that `ffprobe` does not have to be shipped.

use crate::run::{self, Args, Process};
use crate::{Cancel, Ffmpeg, MediaError, Result};
use serde::{Deserialize, Serialize};
use snapclutch_core::Codec;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Info {
    /// Names of the container, such as `mov,mp4,m4a,3gp,3g2,mj2` or `matroska,webm`.
    pub container: String,
    /// Seconds. 0 for a still picture.
    pub duration: f64,
    pub bytes: u64,
    /// `None` if there is only sound. Covers of songs do not count.
    pub video: Option<VideoInfo>,
    pub sounds: Vec<SoundInfo>,
    /// It is a still picture.
    pub still: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VideoInfo {
    /// Place among all streams of the file.
    pub stream: u32,
    /// As FFmpeg calls it: `h264`, `hevc`, `av1`, `vp9`...
    pub codec: String,
    /// As it is shown, after turning it and with square pixels.
    pub width: u32,
    pub height: u32,
    /// The rational number that belongs to `rate`.
    pub fps: f64,
    /// Such as 60000/1001.
    pub rate: (u32, u32),
    /// The time between pictures changes.
    pub variable: bool,
    /// Degrees clockwise that a player turns it: 0, 90, 180 or 270. FFmpeg does this by itself.
    pub rotation: u32,
    pub pixel_format: String,
    pub bits: u32,
    pub hdr: bool,
    /// The file does not say how its colors are meant, but its size says that it is BT.709. Everybody shows it
    /// like that, while FFmpeg would take it for BT.601.
    pub guess_bt709: bool,
    /// Kilobits per second, if the file says it.
    pub bitrate: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SoundInfo {
    /// Place among the audio streams, as in `TrackInfo::index`.
    pub stream: u32,
    pub codec: String,
    pub name: Option<String>,
    pub language: Option<String>,
    pub channels: u32,
    pub sample_rate: u32,
    /// Kilobits per second, if the file says it.
    pub bitrate: Option<u32>,
}

impl VideoInfo {
    /// The codec, if it is one that Snapclutch makes itself.
    pub fn known_codec(&self) -> Option<Codec> {
        match self.codec.as_str() {
            "h264" => Some(Codec::H264),
            "hevc" => Some(Codec::Hevc),
            "av1" => Some(Codec::Av1),
            _ => None,
        }
    }
}

pub fn probe(ffmpeg: &Ffmpeg, path: &Path) -> Result<Info> {
    let bytes = match std::fs::metadata(path) {
        Ok(data) if data.is_file() => data.len(),
        Ok(_) => return Err(MediaError::Unsupported("this is a folder".into())),
        Err(error) => return Err(MediaError::Unsupported(error.to_string())),
    };
    if is_playlist(path) {
        return Err(MediaError::Unsupported("it is only a list of files".into()));
    }
    let mut args = Args::new();
    args.input(path, 0.0, None);
    let mut process = Process::start(ffmpeg, &mut run::command(ffmpeg, &args))?;
    // Without an output it always ends with an error, so only the text matters.
    process.child.wait()?;
    let log = process.take_log();
    let mut info = parse(&log).ok_or_else(|| run::explain(&log))?;
    info.bytes = bytes;
    if let (true, Some(video)) = (info.still, &mut info.video) {
        (video.width, video.height) = shown(ffmpeg, path)?.unwrap_or((video.width, video.height));
    }
    remember(path, bytes, info.video.clone());
    if info.duration <= 0.0 && !info.still {
        info.duration = measure(ffmpeg, path)?;
    }
    Ok(info)
}

/// Whether it is a text that names other files. FFmpeg would open those, and on Windows an address such as
/// `\\server\file` sends the name and the scrambled password of the user there.
fn is_playlist(path: &Path) -> bool {
    let mut start = [0; 1024];
    let read = std::fs::File::open(path).and_then(|mut file| file.read(&mut start));
    let start = String::from_utf8_lossy(&start[..read.unwrap_or(0)]);
    let start = start.trim_start_matches('\u{feff}').trim_start();
    let list = ["#EXTM3U", "ffconcat", "<MPD", "<SmoothStreamingMedia"];
    let xml = start.starts_with("<?xml") && list.iter().any(|name| start.contains(name));
    xml || list.iter().any(|name| start.starts_with(name))
}

/// The size of a photo after it was turned as its EXIF part says. FFmpeg does that while it decodes, and which formats
/// it does it for depends on its version, so only a decoded picture is certain.
fn shown(ffmpeg: &Ffmpeg, path: &Path) -> Result<Option<(u32, u32)>> {
    let mut args = Args::new();
    args.input(path, 0.0, None)
        .add("-map 0:v:0 -frames:v 1 -f null -");
    let log = match run::stream(ffmpeg, &args, &Cancel::default(), &mut |_| Ok(())) {
        Ok(log) => log,
        // Then it is as large as the file says, and whoever wants its pixels gets the error.
        Err(MediaError::Other(_) | MediaError::Unsupported(_)) => return Ok(None),
        Err(error) => return Err(error),
    };
    Ok(size_of_output(&log))
}

fn size_of_output(log: &str) -> Option<(u32, u32)> {
    let output = &log[log.find("Output #0, ")?..];
    let video = output
        .lines()
        .find_map(|line| line.split_once(": Video: "))?;
    parse_video(video.1).map(|video| (video.width, video.height))
}

type Known = HashMap<(PathBuf, u64), Option<VideoInfo>>;

/// The pictures of the files that were looked at. The renderer opens the same file many times, and always after it was
/// probed.
static KNOWN: Mutex<Option<Known>> = Mutex::new(None);

fn remember(path: &Path, bytes: u64, video: Option<VideoInfo>) {
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let known = known.get_or_insert_with(HashMap::new);
    if known.len() > 1000 {
        known.clear();
    }
    known.insert((path.to_owned(), bytes), video);
}

/// What [`probe`] says about the pictures of a file, without asking twice.
pub(crate) fn pictures_of(ffmpeg: &Ffmpeg, path: &Path) -> Option<VideoInfo> {
    let known = || {
        let key = (path.to_owned(), std::fs::metadata(path).ok()?.len());
        let known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        known.as_ref()?.get(&key).cloned()
    };
    known().unwrap_or_else(|| probe(ffmpeg, path).ok()?.video)
}

/// Some recorders write files that do not know how long they are. Then only reading all of it helps.
fn measure(ffmpeg: &Ffmpeg, path: &Path) -> Result<f64> {
    let mut args = Args::new();
    args.input(path, 0.0, None).add("-map 0 -c copy -f null -");
    let mut last = 0.0;
    run::convert(ffmpeg, &args, &Cancel::default(), &mut |progress| {
        last = progress.at;
        Ok(())
    })?;
    Ok(last)
}

#[derive(PartialEq)]
enum Current {
    Nothing,
    Video,
    Sound,
}

fn parse(log: &str) -> Option<Info> {
    let mut info = Info::default();
    let start = log.find("Input #0, ")?;
    let mut lines = log[start..].lines();
    let first = lines.next()?.strip_prefix("Input #0, ")?;
    info.container = first.split(", from ").next()?.to_owned();
    info.still = info.container == "image2" || info.container.ends_with("_pipe");
    let mut current = Current::Nothing;
    for line in lines {
        let text = line.trim();
        if let Some(rest) = text.strip_prefix("Duration: ") {
            if !info.still {
                info.duration = clock(rest.split(',').next()?).unwrap_or(0.0);
            }
        } else if text.starts_with("Stream #0:") {
            current = Current::Nothing;
            if let Some((head, rest)) = text.split_once(": Video: ") {
                if info.video.is_none() && !text.contains("(attached pic)") {
                    let mut video = parse_video(rest)?;
                    video.stream = stream_number(head)?;
                    info.video = Some(video);
                    current = Current::Video;
                }
            } else if let Some((head, rest)) = text.split_once(": Audio: ") {
                let mut sound = parse_sound(rest);
                sound.stream = info.sounds.len() as u32;
                sound.language = language(head);
                info.sounds.push(sound);
                current = Current::Sound;
            }
        } else if current == Current::Video {
            if let Some((_, turn)) = text.split_once("displaymatrix: rotation of ") {
                turn_video(info.video.as_mut()?, turn);
            }
        } else if current == Current::Sound {
            name_sound(info.sounds.last_mut()?, text);
        }
    }
    (info.video.is_some() || !info.sounds.is_empty()).then_some(info)
}

fn clock(text: &str) -> Option<f64> {
    let mut seconds = 0.0;
    for part in text.trim().split(':') {
        seconds = seconds * 60.0 + part.parse::<f64>().ok()?;
    }
    Some(seconds)
}

/// `Stream #0:1[0x2](eng)`
fn stream_number(head: &str) -> Option<u32> {
    let digits = head.strip_prefix("Stream #0:")?;
    let end = digits
        .find(|letter: char| !letter.is_ascii_digit())
        .unwrap_or(digits.len());
    digits[..end].parse().ok()
}

fn language(head: &str) -> Option<String> {
    let language = head.rsplit_once('(')?.1.strip_suffix(')')?;
    (language != "und").then(|| language.to_owned())
}

/// Splits at commas that are not inside of brackets.
fn fields(text: &str) -> Vec<&str> {
    let mut fields = Vec::new();
    let (mut depth, mut start) = (0, 0);
    for (at, letter) in text.char_indices() {
        match letter {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            ',' if depth == 0 => {
                fields.push(text[start..at].trim());
                start = at + 1;
            }
            _ => {}
        }
    }
    fields.push(text[start..].trim());
    fields
}

fn first_word(text: &str) -> String {
    text.split([' ', '(']).next().unwrap_or_default().to_owned()
}

fn number_before<T: std::str::FromStr>(field: &str, unit: &str) -> Option<T> {
    let (number, rest) = field.split_once(' ')?;
    (rest == unit || rest.starts_with(&format!("{unit} ")))
        .then(|| number.parse().ok())
        .flatten()
}

fn parse_video(text: &str) -> Option<VideoInfo> {
    let fields = fields(text);
    let mut video = VideoInfo {
        codec: first_word(fields[0]),
        bits: 8,
        ..Default::default()
    };
    let (mut fps, mut base) = (None, None);
    let mut matrix = None;
    for field in &fields[1..] {
        if let Some((width, height)) = size(field) {
            if video.width == 0 {
                (video.width, video.height) = (width, height);
            }
        } else if video.pixel_format.is_empty() && video.width == 0 {
            video.pixel_format = first_word(field);
            video.bits = depth(&video.pixel_format);
            matrix = matrix_of(field);
            video.hdr = field.contains("smpte2084") || field.contains("arib-std-b67");
        }
        if let Some((_, shape)) = field.split_once("SAR ") {
            let ratio = shape.split(' ').next().and_then(|it| it.split_once(':'));
            if let Some((Ok(across), Ok(down))) =
                ratio.map(|(a, b)| (a.parse::<f64>(), b.parse::<f64>()))
            {
                if across > 0.0 && down > 0.0 {
                    video.width = (f64::from(video.width) * across / down).round() as u32;
                }
            }
        }
        video.bitrate = video.bitrate.or(number_before(field, "kb/s"));
        fps = fps.or(number_before::<f64>(field, "fps"));
        base = base.or(number_before::<f64>(field, "tbr"));
    }
    let plain = ["yuv", "nv12", "p010"]
        .iter()
        .any(|name| video.pixel_format.starts_with(name));
    let large = video.width.min(video.height) >= 720 || video.width.max(video.height) >= 1280;
    video.guess_bt709 = plain && large && matrix.is_none();
    let shown = fps.or(base).filter(|fps| *fps > 0.0).unwrap_or(30.0);
    video.rate = exact_rate(shown);
    video.fps = f64::from(video.rate.0) / f64::from(video.rate.1);
    video.variable = match (fps, base) {
        (Some(fps), Some(base)) => (fps - base).abs() > fps * 0.02,
        _ => false,
    };
    (video.width > 0).then_some(video)
}

/// `yuv420p(tv, bt709, progressive)`, or `yuv420p(tv, unknown/bt709/bt709)` if the three parts differ. The first one
/// is the matrix.
fn matrix_of(field: &str) -> Option<&str> {
    let (_, inside) = field.trim_end_matches(')').split_once('(')?;
    let mut parts = inside
        .split(',')
        .map(|part| part.trim().split('/').next().unwrap_or_default());
    parts.find(|part| {
        part.starts_with("bt")
            || part.starts_with("smpte")
            || matches!(*part, "gbr" | "fcc" | "ycgco")
    })
}

/// `1920x1080 [SAR 1:1 DAR 16:9]`
fn size(field: &str) -> Option<(u32, u32)> {
    let (width, height) = field.split(' ').next()?.split_once('x')?;
    Some((width.parse().ok()?, height.parse().ok()?))
}

fn depth(pixel_format: &str) -> u32 {
    let name = pixel_format.trim_end_matches("le").trim_end_matches("be");
    if name.starts_with("p010") {
        return 10;
    }
    [16, 14, 12, 10, 9]
        .into_iter()
        .find(|bits| name.ends_with(&format!("p{bits}")))
        .unwrap_or(8)
}

/// FFmpeg prints two digits. The rates of television are the only common ones that this rounds.
pub(crate) fn exact_rate(fps: f64) -> (u32, u32) {
    television(fps, 0.006).unwrap_or_else(|| ((fps * 1000.0).round().max(1.0) as u32, 1000))
}

/// The rational number for a rate that was calculated, such as that of a clip at another speed. 23.971 is not 23.976
/// then, and the sound would notice after an hour.
pub(crate) fn calculated_rate(fps: f64) -> (u32, u32) {
    television(fps, 0.0002).unwrap_or_else(|| {
        let by = if (fps * 1000.0).fract() < 1e-6 {
            1000
        } else {
            100_000
        };
        ((fps * f64::from(by)).round().max(1.0) as u32, by)
    })
}

/// A whole number, or a thousandth less than one.
fn television(fps: f64, tolerance: f64) -> Option<(u32, u32)> {
    let whole = fps.round();
    if (fps - whole).abs() < 1e-6 {
        return Some((whole.max(1.0) as u32, 1));
    }
    let nominal = (fps * 1.001).round();
    let near = (fps - nominal * 1000.0 / 1001.0).abs() < tolerance;
    near.then_some((nominal as u32 * 1000, 1001))
}

fn turn_video(video: &mut VideoInfo, turn: &str) {
    let degrees = turn.split(' ').next().and_then(|it| it.parse::<f64>().ok());
    // FFmpeg counts against the clock.
    let quarter = (-degrees.unwrap_or(0.0) / 90.0).round() as i32;
    video.rotation = quarter.rem_euclid(4) as u32 * 90;
    if video.rotation % 180 == 90 {
        std::mem::swap(&mut video.width, &mut video.height);
    }
}

fn parse_sound(text: &str) -> SoundInfo {
    let fields = fields(text);
    let mut sound = SoundInfo {
        codec: first_word(fields[0]),
        ..Default::default()
    };
    for (at, field) in fields.iter().enumerate().skip(1) {
        if let Some(rate) = number_before(field, "Hz") {
            sound.sample_rate = rate;
            sound.channels = fields.get(at + 1).map_or(2, |layout| channels(layout));
        }
        sound.bitrate = sound.bitrate.or(number_before(field, "kb/s"));
    }
    sound
}

fn channels(layout: &str) -> u32 {
    if let Some(count) = number_before(layout, "channels") {
        return count;
    }
    match layout.split('(').next().unwrap_or_default() {
        "mono" => 1,
        "stereo" | "downmix" | "binaural" => 2,
        "quad" => 4,
        "hexagonal" => 6,
        "octagonal" => 8,
        // `5.1` is five and one.
        numbers => {
            let sum: u32 = numbers
                .split('.')
                .filter_map(|part| part.trim().parse::<u32>().ok())
                .sum();
            sum.max(1)
        }
    }
}

fn name_sound(sound: &mut SoundInfo, line: &str) {
    let Some((key, value)) = line.split_once(':') else {
        return;
    };
    let value = value.trim();
    match key.trim() {
        "title" => sound.name = Some(value.to_owned()),
        // MP4 has no other place for a name, but most programs leave their own words there.
        "handler_name" if sound.name.is_none() => {
            let standard = ["SoundHandler", "Core Media Audio", "Sound Media Handler"];
            let standard = standard.contains(&value) || value.contains("GPAC");
            if !standard && !value.is_empty() {
                sound.name = Some(value.to_owned());
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn log(text: &str) -> Info {
        parse(text).unwrap()
    }

    #[test]
    fn a_recording_with_named_sounds() {
        let info = log(
            "Input #0, mov,mp4,m4a,3gp,3g2,mj2, from 'D:\\a, b.mp4':
  Metadata:
    title           : My clip
  Duration: 00:01:49.58, start: 0.000000, bitrate: 29442 kb/s
  Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(tv, bt709, progressive), 1920x1080 [SAR 1:1 DAR 16:9], 29327 kb/s, 59.94 fps, 59.94 tbr, 60k tbn (default)
      Metadata:
        handler_name    : VideoHandler
  Stream #0:1[0x2](und): Audio: aac (LC) (mp4a / 0x6134706D), 48000 Hz, stereo, fltp, 103 kb/s (default)
      Metadata:
        handler_name    : Game
  Stream #0:2[0x3](eng): Audio: opus (Opus / 0x7375704F), 48000 Hz, 5.1(side), fltp, 64 kb/s
      Metadata:
        handler_name    : SoundHandler
At least one output file must be specified",
        );
        assert_eq!(info.container, "mov,mp4,m4a,3gp,3g2,mj2");
        assert_eq!(info.duration, 109.58);
        let video = info.video.unwrap();
        assert_eq!((video.width, video.height), (1920, 1080));
        assert_eq!(video.rate, (60000, 1001));
        assert_eq!(video.bitrate, Some(29327));
        assert!(!video.hdr && !video.variable);
        assert_eq!(info.sounds.len(), 2);
        assert_eq!(info.sounds[0].name.as_deref(), Some("Game"));
        assert_eq!(info.sounds[0].language, None);
        assert_eq!(info.sounds[1].name, None);
        assert_eq!(info.sounds[1].language.as_deref(), Some("eng"));
        assert_eq!((info.sounds[1].stream, info.sounds[1].channels), (1, 6));
    }

    #[test]
    fn a_turned_hdr_phone_video() {
        let info = log("Input #0, mov, from 'x':
  Duration: 00:00:10.02, start: 0.000000, bitrate: 8 kb/s
  Stream #0:0[0x1](und): Video: hevc (Main 10) (hvc1 / 0x31637668), yuv420p10le(tv, bt2020nc/bt2020/arib-std-b67, progressive), 1920x1080, 7000 kb/s, 29.83 fps, 30 tbr, 600 tbn (default)
      Side data:
        DOVI configuration record: version: 1.0, profile: 8
        displaymatrix: rotation of -90.00 degrees");
        let video = info.video.unwrap();
        assert_eq!((video.width, video.height), (1080, 1920));
        assert_eq!((video.rotation, video.bits), (90, 10));
        assert!(video.hdr);
        assert_eq!(video.rate, (29830, 1000));
        assert!(!video.variable);
    }

    #[test]
    fn songs_and_pictures() {
        let song = log("Input #0, mp3, from 'x':
  Duration: 00:03:00.00, start: 0.025057, bitrate: 320 kb/s
  Stream #0:0: Audio: mp3 (mp3float), 44100 Hz, mono, fltp, 320 kb/s
  Stream #0:1: Video: mjpeg (Baseline), yuvj444p(pc, bt470bg/unknown/unknown), 600x600 [SAR 72:72 DAR 1:1], 90k tbr, 90k tbn (attached pic)");
        assert!(song.video.is_none());
        assert_eq!(song.sounds[0].channels, 1);
        let cover = log("Input #0, mov, from 'x':
  Duration: 00:00:02.00, start: 0.000000, bitrate: 787 kb/s
  Stream #0:0[0x0]: Video: png, rgb24(pc, gbr/unknown/unknown), 400x300, 90k tbr, 90k tbn (attached pic)
  Stream #0:1[0x2](und): Video: h264 (High), yuv420p(progressive), 640x360, 787 kb/s, 30 fps, 30 tbr, 15360 tbn");
        assert_eq!(cover.video.unwrap().stream, 1);
        let picture = log("Input #0, png_pipe, from 'x.png':
  Duration: N/A, bitrate: N/A
  Stream #0:0: Video: png, rgba(pc, gbr/unknown/unknown), 64x32, 25 fps, 25 tbr, 25 tbn");
        assert!(picture.still);
        assert_eq!(picture.duration, 0.0);
        assert_eq!(picture.video.unwrap().pixel_format, "rgba");
    }

    #[test]
    fn wide_pixels_and_strange_rates() {
        let video = parse_video("h264, yuv420p, 1440x1080 [SAR 4:3 DAR 16:9], 25 fps").unwrap();
        assert_eq!((video.width, video.height), (1920, 1080));
        assert_eq!(exact_rate(23.98), (24000, 1001));
        assert_eq!(exact_rate(119.88), (120_000, 1001));
        assert_eq!(exact_rate(144.0), (144, 1));
        assert_eq!(exact_rate(37.5), (37500, 1000));
        assert_eq!(depth("p010le"), 10);
        assert_eq!(depth("yuv444p12be"), 12);
        assert_eq!(depth("gbrp"), 8);
    }

    #[test]
    fn calculated_rates_stay_what_they_are() {
        let (over, under) = calculated_rate(60.0 / 2.503);
        assert!((f64::from(over) / f64::from(under) - 60.0 / 2.503).abs() < 1e-5);
        assert_eq!(calculated_rate(24000.0 / 1001.0), (24000, 1001));
        assert_eq!(calculated_rate(59.94), (60000, 1001));
        assert_eq!(calculated_rate(60.0), (60, 1));
        assert_eq!(calculated_rate(37.5), (37500, 1000));
    }

    #[test]
    fn photos_are_as_large_as_ffmpeg_hands_them_out() {
        let log = "Input #0, jpeg_pipe, from 'x':
  Stream #0:0: Video: mjpeg (Baseline), yuvj420p(pc, bt470bg/unknown/unknown), 400x300 [SAR 1:1 DAR 4:3], 25 fps
Output #0, null, to 'pipe:':
  Stream #0:0: Video: wrapped_avframe, yuvj420p(pc, bt470bg/unknown/unknown, progressive), 300x400 [SAR 1:1 DAR 3:4], q=2-31, 200 kb/s, 25 fps, 25 tbn";
        assert_eq!(size_of_output(log), Some((300, 400)));
        assert_eq!(size_of_output("Input #0, png_pipe"), None);
    }

    #[test]
    fn lists_of_files_are_not_opened() {
        let path = std::env::temp_dir().join(format!("snapclutch-list-{}", std::process::id()));
        for (text, list) in [
            ("#EXTM3U\n#EXTINF:1,\n\\\\server\\a.ts", true),
            ("\u{feff}ffconcat version 1.0", true),
            ("<?xml version=\"1.0\"?><MPD>", true),
            ("ID3 #EXTM3U", false),
            ("", false),
        ] {
            std::fs::write(&path, text).unwrap();
            assert_eq!(is_playlist(&path), list, "{text}");
        }
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn colors_without_a_name_are_noticed() {
        let guess = |pixels: &str, size: &str| {
            parse_video(&format!("h264, {pixels}, {size}, 60 fps"))
                .unwrap()
                .guess_bt709
        };
        assert!(guess("yuv420p(progressive)", "1920x1080"));
        assert!(guess(
            "yuv420p(tv, unknown/bt709/bt709, progressive)",
            "1280x720"
        ));
        assert!(!guess("yuv420p(tv, bt709, progressive)", "1920x1080"));
        assert!(!guess(
            "yuv420p(tv, smpte170m/unknown/unknown)",
            "1920x1080"
        ));
        assert!(!guess("yuv420p", "640x360"));
        assert!(!guess("rgba(pc)", "1920x1080"));
    }

    #[test]
    fn garbage_is_no_file() {
        assert_eq!(parse("x: Invalid data found when processing input"), None);
    }
}
