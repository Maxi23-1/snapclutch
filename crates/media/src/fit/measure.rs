//! Tries encodings on short samples of a clip.
//!
//! One FFmpeg does everything: it decodes the samples, encodes them in several ways, decodes the results again and
//! compares them with VMAF at the size at which people watch. VMAF was chosen because it was made for exactly
//! this question, blocks or blur, and because its scale means the same for every clip. XPSNR and SSIM find nearly
//! the same sizes, but their numbers cannot be compared between clips.
//!
//! The encoder is NVENC if it will make the video too, because nothing else says as well what it will do. For all
//! others it is a fast preset of x264, which exists on every computer.

use super::budget::KEY_INTERVAL;
use super::packets::{self, Packet};
use super::search::{self, Meter, Reading, Trial};
use crate::encoders::{Control, Encoder};
use crate::run::{self, Args};
use crate::trim::Cut;
use crate::video::Look;
use crate::{Cancel, Ffmpeg, MediaError, Result, VideoInfo};
use snapclutch_core::Effort;
use std::path::PathBuf;

/// Length of one sample in seconds.
pub const LENGTH: f64 = 0.3;
/// People do not see more than this in a chat, even in full screen.
pub const VIEW: u32 = 1080;
/// How much SSIM two neighbours lose while the camera turns quickly.
const STILL: f64 = 0.15;
/// What NVENC calls the level at which pictures look as they do from x264 at another one.
pub const LEVEL_SHIFT: f64 = 5.0;
/// How many bits the fast preset of x264 needs for what NVENC makes out of one. All rates are given for x264.
pub const CARD_GAIN: f64 = 1.3;

/// A place where a sample starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub at: f64,
    /// There may be no key frame, so everything before it has to be decoded.
    pub exact: bool,
}

/// Where samples are taken from.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Places(PathBuf, Vec<Place>),
    /// A file that is nothing but samples.
    Ready(PathBuf),
}

/// How many samples represent a clip of this length.
pub fn count(duration: f64) -> usize {
    ((duration / 1.5) as usize).clamp(1, 10)
}

/// Spreads some samples over a clip, only at key frames if there are enough of them.
pub fn quick_places(from: f64, to: f64, keys: &[f64], count: usize) -> Vec<Place> {
    let mut places = places(from, to, Some(keys), count);
    if places.iter().filter(|place| !place.exact).count() * 2 > places.len() {
        places.retain(|place| !place.exact);
    }
    places.dedup_by(|a, b| (a.at - b.at).abs() < LENGTH);
    places
}

/// Spreads the samples over a clip, at key frames if there are some close by.
pub fn places(from: f64, to: f64, keys: Option<&[f64]>, count: usize) -> Vec<Place> {
    let last = (to - LENGTH).max(from);
    let gap = (last - from) / count as f64;
    let mut places: Vec<Place> = Vec::new();
    for index in 0..count {
        let at = from + gap * (index as f64 + 0.5);
        let place = match keys {
            // Far apart, the key frame before that moment is certainly another one each time.
            None => Place { at, exact: false },
            Some(keys) => {
                let near = keys
                    .iter()
                    .copied()
                    .filter(|key| (from..=last).contains(key))
                    .min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs()))
                    .filter(|key| (key - at).abs() <= gap / 2.0);
                Place {
                    at: near.unwrap_or(at),
                    exact: near.is_none(),
                }
            }
        };
        places.push(place);
    }
    places
}

/// Kilobits per second of a long video that these samples stand for. Every sample starts with a key frame, but
/// a real video has one only now and then, so they are counted apart. `seconds` is the time that the others take.
fn rate(packets: &[Packet], seconds: f64, fps: f64) -> f64 {
    let sum = |key| {
        let (mut count, mut bytes) = (0.0, 0.0);
        for packet in packets.iter().filter(|packet| packet.key == key) {
            count += 1.0;
            bytes += packet.bytes;
        }
        (count, bytes)
    };
    let ((keys, key_bytes), (others, other_bytes)) = (sum(true), sum(false));
    let key: f64 = if keys > 0.0 { key_bytes / keys } else { 0.0 };
    let bytes = match others > 0.0 && seconds > 0.0 {
        true => other_bytes / seconds * (1.0 - 1.0 / KEY_INTERVAL / fps),
        false => key * (fps - 1.0 / KEY_INTERVAL),
    };
    (bytes + key / KEY_INTERVAL) * 8.0 / 1000.0
}

/// What the recording says about the moments of the samples. Right after a key frame everything is cheap, and samples
/// start there, so without this the rest would be a surprise.
#[derive(Clone, Debug, Default, PartialEq)]
struct Guide {
    /// Bytes per second of the whole cut.
    all: f64,
    /// Bytes of each sample without its first picture.
    each: Vec<f64>,
}

impl Guide {
    fn of(packets: &[Packet], places: &[Place], length: f64, fps: f64) -> Option<Self> {
        let others = |from: f64, to: f64| -> f64 {
            packets
                .iter()
                .filter(|packet| !packet.key && packet.at >= from && packet.at < to)
                .map(|packet| packet.bytes)
                .sum()
        };
        let each: Vec<f64> = places
            .iter()
            .map(|place| others(place.at + 0.5 / fps, place.at + length - 0.5 / fps))
            .collect();
        let (first, last) = (packets.first()?.at, packets.last()?.at);
        let all = others(first, last + 1.0) / (last - first).max(length);
        (each.iter().sum::<f64>() > 0.0 && all > 0.0).then_some(Self { all, each })
    }
}

/// How large one sample got next to how large it was in the recording.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub at: f64,
    /// Bytes for each byte of the recording.
    pub share: f64,
}

pub struct Samples<'a> {
    pub ffmpeg: &'a Ffmpeg,
    pub cancel: &'a Cancel,
    pub video: &'a VideoInfo,
    pub source: Source,
    /// Size and rate of the best possible result.
    pub look: Look,
    movement: Option<f64>,
    /// In one sample. Even, so that half of them is a whole number too.
    pictures: u32,
    guide: Option<Guide>,
    /// NVENC, if it makes the video.
    card: Option<Encoder>,
    /// This FFmpeg can compare pictures.
    sees: bool,
}

/// What came out of some trials.
struct Tried {
    streams: Vec<Vec<Packet>>,
    scores: Option<Vec<f64>>,
}

impl<'a> Samples<'a> {
    pub fn new(
        ffmpeg: &'a Ffmpeg,
        cancel: &'a Cancel,
        video: &'a VideoInfo,
        source: Source,
        look: Look,
        card: Option<Encoder>,
    ) -> Self {
        Self {
            ffmpeg,
            cancel,
            video,
            source,
            look,
            movement: None,
            pictures: ((look.fps() * LENGTH / 2.0).round() as u32 * 2).max(2),
            guide: None,
            card,
            sees: true,
        }
    }

    /// The packets of the recording make the rates more certain.
    pub fn guided_by(mut self, packets: &[Packet]) -> Self {
        if let Source::Places(_, places) = &self.source {
            self.guide = Guide::of(packets, places, self.length(), self.video.fps);
        }
        self
    }

    /// Seconds of one sample.
    fn length(&self) -> f64 {
        f64::from(self.pictures) / self.look.fps()
    }

    /// Opens the samples. The start of the graph joins them, and ends without a name. `first` is the number of
    /// inputs that are there already.
    fn inputs(&self, args: &mut Args, first: usize) -> String {
        let number = self.pictures;
        let (over, under) = self.look.rate;
        let time = format!("setpts=N*{under}/{over}/TB");
        let mut pace = match self.look.rate == self.video.rate && !self.video.variable {
            true => String::new(),
            false => format!("fps={over}/{under},"),
        };
        if self.video.guess_bt709 {
            // Otherwise a finished file that says it would seem to have other colors.
            pace += "setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709,";
        }
        match &self.source {
            Source::Ready(path) => {
                args.add("-an -sn -dn").input(path, 0.0, None);
                format!("[{first}:v:0]{pace}{time},")
            }
            Source::Places(path, places) => {
                let mut graph = String::new();
                for (index, place) in places.iter().enumerate() {
                    // They are decoded one after the other, so many threads for each only take memory.
                    args.add("-an -sn -dn -threads 3");
                    let mut at = place.at;
                    if !place.exact {
                        // A hair later, because rounding down would find the key frame before.
                        args.add("-noaccurate_seek");
                        at += 0.1 / self.video.fps;
                    }
                    args.input(path, at, None);
                    graph += &format!(
                        "[{}:{}]{pace}trim=end_frame={number},{time}[s{first}_{index}];",
                        first + index,
                        self.video.stream
                    );
                }
                for index in 0..places.len() {
                    graph += &format!("[s{first}_{index}]");
                }
                graph += &format!("concat=n={},", places.len());
                graph
            }
        }
    }

    /// Scales, and brings HDR to what a normal screen shows. Players enlarge more softly than Lanczos does.
    fn scale(&self, width: u32, height: u32, flags: &str) -> String {
        let colors = match self.video.hdr {
            true => ":out_color_matrix=bt709:out_primaries=bt709:out_transfer=bt709:out_range=tv",
            false => "",
        };
        format!("scale={width}:{height}:flags={flags}{colors},setsar=1")
    }

    fn sized(&self, lines: u32) -> (u32, u32) {
        let look = Look::of(
            &VideoInfo {
                width: self.look.width,
                height: self.look.height,
                ..self.video.clone()
            },
            lines,
            0,
        );
        (look.width, look.height)
    }

    /// Picks the pictures that are compared. Two neighbours each time, because VMAF looks at the movement
    /// between them. More of them hardly change the result, but this is what takes the time.
    fn pairs(&self, half: bool) -> String {
        let number = self.pictures / if half { 2 } else { 1 };
        let first = number / 2;
        format!(
            "select='between(mod(n,{number}),{first},{})',setpts=N/TB",
            first + 1
        )
    }

    /// Encodes all trials at once and compares them with the samples if `see` is true.
    fn run(&mut self, trials: &[Trial], see: bool) -> Result<Tried> {
        let mut args = Args::new();
        args.add("-filter_complex_threads 3");
        let mut graph = self.inputs(&mut args, 0);
        let users = |half| trials.iter().filter(|trial| trial.half == half).count();
        let references: Vec<bool> = [false, true]
            .into_iter()
            .filter(|&half| see && users(half) > 0)
            .collect();
        let moves = self.movement.is_none();
        let copies = trials.len() + references.len() + usize::from(moves);
        graph += &format!("split={copies}");
        for index in 0..copies {
            graph += &format!("[c{index}]");
        }
        let format = match self.card {
            Some(_) => "nv12",
            None => "yuv420p",
        };
        for (index, trial) in trials.iter().enumerate() {
            let (width, height) = self.sized(trial.lines);
            let every = if trial.half {
                "select='not(mod(n,2))',"
            } else {
                ""
            };
            let scale = self.scale(width, height, "lanczos");
            graph += &format!(";[c{index}]{every}{scale},format={format}[o{index}]");
        }
        let (width, height) = self.sized(VIEW);
        let shown = self.scale(width, height, "bicubic") + ",format=yuv420p";
        for (at, &half) in references.iter().enumerate() {
            let every = if half { "select='not(mod(n,2))'," } else { "" };
            graph += &format!(
                ";[c{}]{every}{},{shown},split={}",
                trials.len() + at,
                self.pairs(half),
                users(half)
            );
            for (index, _) in trials
                .iter()
                .enumerate()
                .filter(|(_, trial)| trial.half == half)
            {
                graph += &format!("[r{index}]");
            }
        }
        if moves {
            let (width, height) = self.sized(180);
            graph += &format!(
                ";[c{}]{},format=yuv420p,split[m0][m1];[m0]select='not(mod(n,2))',setpts=N/TB[even];[m1]select='mod(n,2)',setpts=N/TB[odd];[even][odd]ssim@movement[same]",
                copies - 1,
                self.scale(width, height, "bilinear")
            );
        }
        args.pair("-filter_complex", graph);
        for index in 0..trials.len() {
            args.pair("-map", format!("[o{index}]"));
        }
        let level = match self.card {
            Some(card) => {
                args.pair("-c:v", card.name().unwrap_or("h264_nvenc"));
                args.join(card.options(Effort::Balanced, Control::Level(30.0), self.look.fps()));
                "-cq"
            }
            // Every thread holds pictures, and there are several encoders at once.
            None => {
                args.add("-c:v libx264 -preset superfast -threads 6 -bf 3 -sc_threshold 0");
                "-crf"
            }
        };
        for (index, trial) in trials.iter().enumerate() {
            let shift = if self.card.is_some() {
                LEVEL_SHIFT
            } else {
                0.0
            };
            let pictures = self.pictures / if trial.half { 2 } else { 1 };
            args.pair(
                &format!("{level}:v:{index}"),
                format!("{:.2}", trial.level + shift),
            );
            args.pair(&format!("-g:v:{index}"), pictures.to_string());
        }
        args.add("-fps_mode passthrough -f framecrc pipe:1");
        if see {
            let mut graph = Vec::new();
            for (index, trial) in trials.iter().enumerate() {
                args.pair("-dec", format!("0:{index}"));
                graph.push(format!(
                    "[dec:{index}]{},{shown}[d{index}];[d{index}][r{index}]libvmaf@trial{index}=n_threads=4[v{index}]",
                    self.pairs(trial.half)
                ));
            }
            args.pair("-filter_complex", graph.join(";"));
            for index in 0..trials.len() {
                args.pair("-map", format!("[v{index}]"));
            }
        }
        if moves {
            args.add("-map [same]");
        }
        if see || moves {
            args.add("-fps_mode passthrough -f null -");
        }
        let mut data = Vec::new();
        let log = run::stream(self.ffmpeg, &args, self.cancel, &mut |piece| {
            data.extend_from_slice(piece);
            Ok(())
        })?;
        if moves {
            let same = number_after(&log, "ssim@movement ", "All:").unwrap_or(0.9);
            self.movement = Some(((1.0 - same) / STILL).clamp(0.0, 1.0));
        }
        let scores = (0..trials.len())
            .map(|index| number_after(&log, &format!("libvmaf@trial{index} "), "VMAF score: "))
            .collect::<Option<Vec<_>>>();
        if see && scores.is_none() {
            return Err(MediaError::Other(
                "the pictures could not be compared".into(),
            ));
        }
        Ok(Tried {
            streams: packets::read(&String::from_utf8_lossy(&data), trials.len()),
            scores: scores.filter(|_| see),
        })
    }

    /// The same, but with less if something does not work here.
    fn try_out(&mut self, trials: &[Trial], see: bool) -> Result<Tried> {
        loop {
            let see = see && self.sees;
            match self.run(trials, see) {
                // Too many videos at once for the card, or no memory left on it.
                Err(MediaError::Other(_) | MediaError::Unsupported(_)) if self.card.is_some() => {
                    self.card = None
                }
                // An FFmpeg that somebody else built may not have it. Ours always does.
                Err(MediaError::Other(_) | MediaError::Unsupported(_)) if see => self.sees = false,
                result => return result,
            }
        }
    }

    /// Kilobits per second that a trial stands for.
    fn rate(&self, trial: &Trial, packets: &[Packet]) -> f64 {
        let samples = match &self.source {
            Source::Places(_, places) => places.len() as f64,
            Source::Ready(_) => packets.iter().filter(|packet| packet.key).count() as f64,
        };
        let fps = self.look.fps() / if trial.half { 2.0 } else { 1.0 };
        // A sample has one picture less than its length, which is the key frame.
        let own = samples * (self.length() - 1.0 / fps).max(0.0);
        // Bytes of the recording count instead of time.
        let seconds = match &self.guide {
            Some(guide) => guide.each.iter().sum::<f64>() / guide.all,
            None => own,
        };
        let gain = if self.card.is_some() { CARD_GAIN } else { 1.0 };
        rate(packets, seconds, fps) * gain
    }

    /// Tries one encoding, and also says how each sample did.
    pub fn glance(&mut self, trial: Trial) -> Result<(Reading, Vec<Span>)> {
        let tried = self.try_out(&[trial], true)?;
        let packets = &tried.streams[0];
        let reading = Reading {
            rate: self.rate(&trial, packets),
            score: tried.scores.map_or(f64::NAN, |scores| scores[0]),
        };
        let mut spans = Vec::new();
        if let (Some(guide), Source::Places(_, places)) = (&self.guide, &self.source) {
            for (index, (place, &before)) in places.iter().zip(&guide.each).enumerate() {
                let here = |packet: &&Packet| {
                    !packet.key && (packet.at / self.length() + 0.01) as usize == index
                };
                let bytes: f64 = packets.iter().filter(here).map(|packet| packet.bytes).sum();
                if before > 0.0 && bytes > 0.0 {
                    spans.push(Span {
                        at: place.at,
                        share: bytes / before,
                    });
                }
            }
        }
        Ok((reading, spans))
    }
}

/// Compares a finished file with the cut it was made from. `look` is the size of the source at the rate of the
/// file, or twice that if the file has `half` of the pictures.
pub fn quality(
    ffmpeg: &Ffmpeg,
    cancel: &Cancel,
    (cut, source): (&Cut, &VideoInfo),
    (file, result): (&std::path::Path, &VideoInfo),
    look: Look,
    half: bool,
) -> Result<f64> {
    // Both have to start with the same picture, so the places are counted in pairs of pictures from the start.
    // Aiming a little before each one makes sure that it is the first that comes out.
    let pair = 2.0 / look.fps();
    let length = cut.length();
    let places: Vec<_> = places(0.0, length, Some(&[]), count(length))
        .iter()
        .map(|place| ((place.at / pair).round() * pair - 0.05 * pair).max(0.0))
        .collect();
    let from = |start: f64| {
        let exact = |at: &f64| Place {
            at: start + at,
            exact: true,
        };
        places.iter().map(exact).collect::<Vec<_>>()
    };
    let there = Source::Places(cut.path.clone(), from(cut.from));
    let here = Source::Places(file.to_owned(), from(0.0));
    let samples = Samples::new(ffmpeg, cancel, source, there, look, None);
    let shown = Look {
        width: result.width,
        height: result.height,
        rate: result.rate,
    };
    let mut copies = Samples::new(ffmpeg, cancel, result, here, shown, None);
    copies.pictures = samples.pictures / if half { 2 } else { 1 };
    let mut args = Args::new();
    let before = samples.inputs(&mut args, 0);
    let after = copies.inputs(&mut args, places.len());
    let (width, height) = samples.sized(VIEW);
    let every = if half { "select='not(mod(n,2))'," } else { "" };
    args.pair(
        "-filter_complex",
        format!(
            "{before}split[c0][c1];[c0]{every}{pairs},{},format=yuv420p[a];\
             {after}{pairs},{},format=yuv420p[b];[b][a]libvmaf@trial=n_threads=4[v];\
             [c1]scale=320:180:flags=bilinear,format=yuv420p,split[m0][m1];\
             [m0]select='not(mod(n,2))',setpts=N/TB[even];\
             [m1]select='mod(n,2)',setpts=N/TB[odd];[even][odd]ssim@movement[same]",
            samples.scale(width, height, "bicubic"),
            copies.scale(width, height, "bicubic"),
            pairs = samples.pairs(half),
        ),
    );
    args.add("-map [v] -map [same] -fps_mode passthrough -f null -");
    let log = run::stream(ffmpeg, &args, cancel, &mut |_| Ok(()))?;
    let score = number_after(&log, "libvmaf@trial ", "VMAF score: ")
        .ok_or_else(|| MediaError::Other("the pictures could not be compared".into()))?;
    let same = number_after(&log, "ssim@movement ", "All:").unwrap_or(0.9);
    let smooth = match half {
        true => search::smoothness((1.0 - same) / STILL),
        false => 1.0,
    };
    Ok(score * smooth)
}

/// Reads a number that the filter called `name` wrote to the log.
fn number_after(log: &str, name: &str, text: &str) -> Option<f64> {
    let line = log
        .lines()
        .rev()
        .find(|line| line.contains(name) && line.contains(text))?;
    let rest = &line[line.find(text)? + text.len()..];
    let end = rest
        .find(|letter: char| !letter.is_ascii_digit() && letter != '.')
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}

impl Meter for Samples<'_> {
    fn rates(&mut self, trials: &[Trial]) -> Result<Vec<f64>> {
        let tried = self.try_out(trials, false)?;
        let rate = |(trial, packets): (&Trial, &Vec<Packet>)| self.rate(trial, packets);
        Ok(trials.iter().zip(&tried.streams).map(rate).collect())
    }

    fn readings(&mut self, trials: &[Trial]) -> Result<Option<Vec<Reading>>> {
        if !self.sees {
            return Ok(None);
        }
        let tried = self.try_out(trials, true)?;
        let Some(scores) = tried.scores else {
            return Ok(None);
        };
        let reading = |((trial, packets), score): ((&Trial, &Vec<Packet>), f64)| Reading {
            rate: self.rate(trial, packets),
            score,
        };
        let all = trials.iter().zip(&tried.streams).zip(scores);
        Ok(Some(all.map(reading).collect()))
    }

    fn movement(&self) -> f64 {
        self.movement.unwrap_or(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_are_spread_and_like_key_frames() {
        let keys: Vec<f64> = (0..30).map(f64::from).collect();
        let found = places(0.0, 30.0, Some(&keys), 10);
        assert_eq!(found.len(), 10);
        assert!(found
            .iter()
            .all(|place| !place.exact && place.at.fract() == 0.0));
        assert!(found.windows(2).all(|pair| pair[0].at < pair[1].at));
        // With only one key frame, most of them have to be decoded up to there.
        let found = places(0.0, 30.0, Some(&[0.0]), 10);
        assert!(found.iter().filter(|place| place.exact).count() >= 9);
        assert!(found.iter().all(|place| place.at + LENGTH <= 30.0));
    }

    #[test]
    fn tiny_clips_have_one_sample() {
        assert_eq!(
            places(5.0, 5.2, Some(&[]), 1),
            [Place {
                at: 5.0,
                exact: true
            }]
        );
        assert_eq!(count(2.0), 1);
        assert_eq!(count(1e6), 10);
    }

    #[test]
    fn quick_samples_decode_nothing_twice() {
        let keys: Vec<f64> = (0..8).map(|key| f64::from(key) * 250.0 / 60.0).collect();
        let found = quick_places(5.0, 35.0, &keys, 8);
        assert!(found.len() >= 6 && found.iter().all(|place| !place.exact));
        // Without key frames there is no other way.
        assert_eq!(quick_places(5.0, 35.0, &[], 8).len(), 8);
    }

    fn packet(at: f64, bytes: f64, key: bool) -> Packet {
        Packet { at, bytes, key }
    }

    #[test]
    fn key_frames_count_once_in_a_while() {
        let packets = [
            packet(0.0, 50_000.0, true),
            packet(0.0, 1000.0, false),
            packet(0.0, 1000.0, false),
        ];
        // 60 pictures of 1000 bytes, and a fifth of a key frame, less what it replaces.
        let found = rate(&packets, 2.0 / 60.0, 60.0);
        assert!((found - 8.0 * (59.8 + 10.0)).abs() < 0.01, "{found}");
        assert_eq!(rate(&[], 0.0, 60.0), 0.0);
    }

    #[test]
    fn the_recording_says_how_typical_a_sample_is() {
        // Pictures get twice as large after the first half of a second.
        let packets: Vec<_> = (0..120)
            .map(|at| {
                packet(
                    f64::from(at) / 60.0,
                    if at < 30 { 500.0 } else { 1000.0 },
                    at == 0,
                )
            })
            .collect();
        let place = Place {
            at: 0.0,
            exact: false,
        };
        let guide = Guide::of(&packets, &[place], 0.3, 60.0).unwrap();
        assert_eq!(guide.each, [17.0 * 500.0]);
        assert!((guide.all / (29.0 * 500.0 + 90.0 * 1000.0) * (119.0 / 60.0) - 1.0).abs() < 1e-6);
        assert_eq!(Guide::of(&[], &[place], 0.3, 60.0), None);
    }

    #[test]
    fn numbers_are_found_in_the_log() {
        let log = "[libvmaf@trial1 @ 0x1] VMAF score: 81.25\n[ssim@movement @ 0x2] SSIM Y:0.9 (1) All:0.931 (11.2)\n";
        assert_eq!(
            number_after(log, "libvmaf@trial1 ", "VMAF score: "),
            Some(81.25)
        );
        assert_eq!(number_after(log, "ssim@movement ", "All:"), Some(0.931));
        assert_eq!(number_after(log, "libvmaf@trial0 ", "VMAF score: "), None);
    }
}
