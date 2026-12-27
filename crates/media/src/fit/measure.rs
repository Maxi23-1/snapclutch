//! Tries encodings on short samples of a clip.
//!
//! The samples are encoded with a fast preset of x264, which exists on every computer and gives the same answer
//! everywhere. They are compared with VMAF at the size at which people watch. It was chosen because it was made
//! for exactly this question, blocks or blur, and because its scale means the same for every clip. XPSNR and
//! SSIM find nearly the same sizes, but their numbers cannot be compared between clips.

use super::budget::KEY_INTERVAL;
use super::search::{self, Meter, Reading, Trial};
use crate::run::{self, Args};
use crate::trim::Cut;
use crate::video::Look;
use crate::{Cancel, Ffmpeg, MediaError, Result, VideoInfo};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// Length of one sample in seconds.
pub const LENGTH: f64 = 0.3;
/// People do not see more than this in a chat, even in full screen.
pub const VIEW: u32 = 1080;
/// Up to this length, the key frames of a clip are looked up, so that samples can start on them.
const LOOK_UP: f64 = 600.0;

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

/// Spreads the samples over a clip, at key frames if there are some close by.
pub fn places(from: f64, to: f64, keys: Option<&[f64]>) -> Vec<Place> {
    let count = count(to - from);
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

/// The times of all key frames between `from` and `to`.
pub fn keys(
    ffmpeg: &Ffmpeg,
    path: &Path,
    video: &VideoInfo,
    from: f64,
    to: f64,
) -> Option<Vec<f64>> {
    if to - from > LOOK_UP {
        return None;
    }
    let mut args = Args::new();
    args.add("-an -sn -dn -discard nokey -copyts -noaccurate_seek");
    args.input(path, from, Some(to - from));
    args.pair("-map", format!("0:{}", video.stream));
    args.add("-c copy -copypriorss 1 -f framecrc pipe:1");
    let text = run::output(ffmpeg, &args, &Cancel::default()).ok()?;
    let packets = Packets::read(&String::from_utf8_lossy(&text), 1);
    Some(
        packets
            .streams
            .into_iter()
            .next()?
            .into_iter()
            .filter(|packet| packet.key)
            .map(|packet| packet.at)
            .collect(),
    )
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Packet {
    at: f64,
    bytes: f64,
    key: bool,
}

/// What the `framecrc` format says about the packets of each stream.
struct Packets {
    streams: Vec<Vec<Packet>>,
}

impl Packets {
    fn read(text: &str, count: usize) -> Self {
        let mut bases = vec![1.0; count];
        let mut streams = vec![Vec::new(); count];
        for line in text.lines() {
            if let Some((stream, base)) =
                line.strip_prefix("#tb ").and_then(|it| it.split_once(": "))
            {
                let value = base.trim().split_once('/').and_then(|(number, by)| {
                    Some(number.parse::<f64>().ok()? / by.parse::<f64>().ok()?)
                });
                if let (Ok(stream), Some(value)) = (stream.parse::<usize>(), value) {
                    if let Some(base) = bases.get_mut(stream) {
                        *base = value;
                    }
                }
                continue;
            }
            let mut fields = line.split(',').map(str::trim);
            let mut number = || fields.next()?.parse::<f64>().ok();
            let (Some(stream), Some(_), Some(time), Some(_), Some(bytes)) =
                (number(), number(), number(), number(), number())
            else {
                continue;
            };
            let stream = stream as usize;
            if stream < count {
                streams[stream].push(Packet {
                    at: time * bases[stream],
                    bytes,
                    // Only packets that are not key frames have flags at the end.
                    key: !line.contains("F=0x"),
                });
            }
        }
        Self { streams }
    }
}

/// Kilobits per second of a long video that these samples stand for. Every sample starts with a key frame, but
/// a real video has one only now and then, so they are counted apart.
fn rate(packets: &[Packet], fps: f64) -> f64 {
    let (mut keys, mut key_bytes, mut others, mut other_bytes) = (0.0, 0.0, 0.0, 0.0);
    for packet in packets {
        if packet.key {
            keys += 1.0;
            key_bytes += packet.bytes;
        } else {
            others += 1.0;
            other_bytes += packet.bytes;
        }
    }
    let key: f64 = if keys > 0.0 { key_bytes / keys } else { 0.0 };
    let other: f64 = if others > 0.0 {
        other_bytes / others
    } else {
        key
    };
    let bytes = other * (fps - 1.0 / KEY_INTERVAL) + key / KEY_INTERVAL;
    bytes * 8.0 / 1000.0
}

pub struct Samples<'a> {
    pub ffmpeg: &'a Ffmpeg,
    pub cancel: &'a Cancel,
    pub video: &'a VideoInfo,
    pub source: Source,
    /// Size and rate of the best possible result.
    pub look: Look,
    pub movement: f64,
    /// In one sample. Even, so that half of them is a whole number too.
    pictures: u32,
    folder: PathBuf,
}

impl<'a> Samples<'a> {
    pub fn new(
        ffmpeg: &'a Ffmpeg,
        cancel: &'a Cancel,
        video: &'a VideoInfo,
        source: Source,
        look: Look,
    ) -> Result<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let folder =
            std::env::temp_dir().join(format!("snapclutch-fit-{}-{number}", std::process::id()));
        std::fs::create_dir_all(&folder)?;
        Ok(Self {
            ffmpeg,
            cancel,
            video,
            source,
            look,
            movement: 1.0,
            pictures: ((look.fps() * LENGTH / 2.0).round() as u32 * 2).max(2),
            folder,
        })
    }

    /// Opens the samples. The start of the graph joins them, and ends without a name.
    fn inputs(&self, args: &mut Args) -> String {
        let number = self.pictures;
        let (over, under) = self.look.rate;
        let time = format!("setpts=N*{under}/{over}/TB");
        let pace = match self.look.rate == self.video.rate && !self.video.variable {
            true => String::new(),
            false => format!("fps={over}/{under},"),
        };
        match &self.source {
            Source::Ready(path) => {
                args.add("-an -sn -dn").input(path, 0.0, None);
                format!("[0:v:0]{pace}{time},")
            }
            Source::Places(path, places) => {
                let mut graph = String::new();
                for (index, place) in places.iter().enumerate() {
                    // They are decoded one after the other, so many threads for each only take memory.
                    args.add("-an -sn -dn -threads 3");
                    if !place.exact {
                        args.add("-noaccurate_seek");
                    }
                    args.input(path, place.at, None);
                    graph += &format!(
                        "[{index}:{}]{pace}trim=end_frame={number},{time}[s{index}];",
                        self.video.stream
                    );
                }
                for index in 0..places.len() {
                    graph += &format!("[s{index}]");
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
        format!("scale={width}:{height}:flags={flags}{colors},setsar=1,format=yuv420p")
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
        format!("select='between(mod(n,{number}),{first},{})'", first + 1)
    }

    fn reference(&self, half: bool) -> PathBuf {
        self.folder
            .join(if half { "half.mkv" } else { "whole.mkv" })
    }

    /// Encodes all trials at once. Every stream of the result is one of them. The `first` time it also looks at
    /// the movement and keeps the pictures to compare with, so that nothing has to be decoded again for that.
    fn encode(&mut self, trials: &[Trial], first: bool, output: &[&str]) -> Result<Vec<u8>> {
        let mut args = Args::new();
        let mut graph = self.inputs(&mut args);
        let copies = trials.len() + if first { 3 } else { 0 };
        graph += &format!("split={copies}");
        for index in 0..copies {
            graph += &format!("[c{index}]");
        }
        for (index, trial) in trials.iter().enumerate() {
            let (width, height) = self.sized(trial.lines);
            let every = if trial.half {
                "select='not(mod(n,2))',"
            } else {
                ""
            };
            let scale = self.scale(width, height, "lanczos");
            graph += &format!(";[c{index}]{every}{scale}[o{index}]");
        }
        if first {
            let at = trials.len();
            let (width, height) = self.sized(VIEW);
            let scale = self.scale(width, height, "bicubic");
            graph += &format!(
                ";[c{at}]{},{scale}[whole];[c{}]select='not(mod(n,2))',{},{scale}[half]",
                self.pairs(false),
                at + 1,
                self.pairs(true)
            );
            let (width, height) = self.sized(180);
            graph += &format!(
                ";[c{}]{},split[m0][m1];[m0]select='not(mod(n,2))',setpts=N/TB[even];[m1]select='mod(n,2)',setpts=N/TB[odd];[even][odd]ssim@movement[same]",
                at + 2,
                self.scale(width, height, "bilinear")
            );
        }
        args.pair("-filter_complex", graph);
        for (index, trial) in trials.iter().enumerate() {
            let pictures = self.pictures / if trial.half { 2 } else { 1 };
            args.pair("-map", format!("[o{index}]"));
            args.pair(&format!("-crf:v:{index}"), format!("{:.2}", trial.level));
            args.pair(&format!("-g:v:{index}"), pictures.to_string());
        }
        // Every thread holds pictures, and there are several encoders at once.
        args.add(
            "-c:v libx264 -preset superfast -threads 6 -bf 3 -sc_threshold 0 -fps_mode passthrough",
        );
        for word in output {
            args.one(*word);
        }
        if first {
            for half in [false, true] {
                args.pair("-map", if half { "[half]" } else { "[whole]" });
                args.add("-c:v libx264 -preset ultrafast -qp 0 -threads 4 -fps_mode passthrough");
                args.path(&self.reference(half));
            }
            args.add("-map [same] -fps_mode passthrough -f null -");
        }
        let (data, log) = self.run(&args)?;
        if first {
            // 0.85 is a camera that turns quickly.
            let same = number_after(&log, "ssim@movement ", "All:").unwrap_or(0.9);
            self.movement = ((1.0 - same) / 0.15).clamp(0.0, 1.0);
        }
        Ok(data)
    }

    fn run(&self, args: &Args) -> Result<(Vec<u8>, String)> {
        let mut again = true;
        loop {
            let mut data = Vec::new();
            let result = run::stream(self.ffmpeg, args, self.cancel, &mut |piece| {
                data.extend_from_slice(piece);
                Ok(())
            });
            match result {
                // Seen once in a while on a computer that was short of memory. The same call works then.
                Err(MediaError::Other(text)) if again && !text.contains("libvmaf") => again = false,
                result => return Ok((data, result?)),
            }
        }
    }

    /// Compares the streams of `file` with the samples. `halves` says which of them have half the pictures.
    fn compare(&self, file: &Path, halves: &[bool]) -> Result<(Vec<f64>, Packets)> {
        let mut args = Args::new();
        args.add("-threads 2")
            .input(&self.reference(false), 0.0, None);
        args.add("-threads 2")
            .input(&self.reference(true), 0.0, None);
        args.add("-threads 4").input(file, 0.0, None);
        let (width, height) = self.sized(VIEW);
        let scale = self.scale(width, height, "bicubic");
        let mut graph = Vec::new();
        for reference in [false, true] {
            let users: Vec<_> = (0..halves.len())
                .filter(|&index| halves[index] == reference)
                .collect();
            if users.is_empty() {
                continue;
            }
            let names: String = users.iter().map(|index| format!("[a{index}]")).collect();
            graph.push(format!(
                "[{}:v]setpts=N/TB,split={}{names}",
                usize::from(reference),
                users.len()
            ));
        }
        for (index, &half) in halves.iter().enumerate() {
            graph.push(format!(
                "[2:v:{index}]{},{scale},setpts=N/TB[b{index}];[b{index}][a{index}]libvmaf@trial{index}=n_threads=4[v{index}]",
                self.pairs(half)
            ));
        }
        args.pair("-filter_complex", graph.join(";"));
        args.add("-map 2:v -c copy -f framecrc pipe:1");
        for index in 0..halves.len() {
            args.pair("-map", format!("[v{index}]"));
        }
        args.add("-fps_mode passthrough -f null -");
        let (data, log) = self.run(&args)?;
        let scores = (0..halves.len())
            .map(|index| number_after(&log, &format!("libvmaf@trial{index} "), "VMAF score: "))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| MediaError::Other("the pictures could not be compared".into()))?;
        let packets = Packets::read(&String::from_utf8_lossy(&data), halves.len());
        Ok((scores, packets))
    }

    fn fps(&self, trial: &Trial) -> f64 {
        self.look.fps() / if trial.half { 2.0 } else { 1.0 }
    }
}

/// Compares a finished file with the cut it was made from. `look` is the size of the source at the rate of the
/// file, or twice that if the file has `half` of the pictures.
pub fn quality(
    ffmpeg: &Ffmpeg,
    cancel: &Cancel,
    (cut, source): (&Cut, &VideoInfo),
    (file, result): (&Path, &VideoInfo),
    look: Look,
    half: bool,
) -> Result<f64> {
    // Both have to start with the same picture, so the places are counted in pairs of pictures from the start.
    // Aiming a little before each one makes sure that it is the first that comes out.
    let pair = 2.0 / look.fps();
    let places: Vec<_> = places(0.0, cut.length(), Some(&[]))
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
    let mut samples = Samples::new(ffmpeg, cancel, source, there, look)?;
    // Without a loss, only to have all samples of the file in one place.
    let shown = Look {
        width: result.width,
        height: result.height,
        rate: result.rate,
    };
    let mut copies = Samples::new(ffmpeg, cancel, result, here, shown)?;
    copies.pictures = samples.pictures / if half { 2 } else { 1 };
    let trial = |lines, level| Trial {
        lines,
        half: false,
        level,
    };
    let path = samples.folder.join("result.mkv");
    let name = path.to_string_lossy();
    copies.encode(
        &[trial(shown.lines(), 1.0)],
        false,
        &["-f", "matroska", &name],
    )?;
    samples.rates(&[trial(look.lines().min(180), 30.0)])?;
    let (scores, _) = samples.compare(&path, &[half])?;
    let smooth = if half {
        search::smoothness(samples.movement)
    } else {
        1.0
    };
    Ok(scores[0] * smooth)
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
        let first = !self.reference(false).exists();
        let data = self.encode(trials, first, &["-f", "framecrc", "pipe:1"])?;
        let packets = Packets::read(&String::from_utf8_lossy(&data), trials.len());
        Ok(trials
            .iter()
            .zip(&packets.streams)
            .map(|(trial, packets)| rate(packets, self.fps(trial)))
            .collect())
    }

    fn readings(&mut self, trials: &[Trial]) -> Result<Option<Vec<Reading>>> {
        let file = self.folder.join("trials.mkv");
        let name = file.to_string_lossy();
        self.encode(trials, false, &["-f", "matroska", &name])?;
        let halves: Vec<_> = trials.iter().map(|trial| trial.half).collect();
        let (scores, packets) = match self.compare(&file, &halves) {
            // An FFmpeg that somebody else built may not have it. Ours always does.
            Err(MediaError::Other(text)) if text.contains("libvmaf") => return Ok(None),
            result => result?,
        };
        let readings = trials
            .iter()
            .zip(scores)
            .zip(&packets.streams)
            .map(|((trial, score), packets)| Reading {
                rate: rate(packets, self.fps(trial)),
                score,
            })
            .collect();
        Ok(Some(readings))
    }

    fn movement(&self) -> f64 {
        self.movement
    }
}

impl Drop for Samples<'_> {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_are_spread_and_like_key_frames() {
        let keys: Vec<f64> = (0..30).map(f64::from).collect();
        let found = places(0.0, 30.0, Some(&keys));
        assert_eq!(found.len(), 10);
        assert!(found
            .iter()
            .all(|place| !place.exact && place.at.fract() == 0.0));
        assert!(found.windows(2).all(|pair| pair[0].at < pair[1].at));
        // With only one key frame, most of them have to be decoded up to there.
        let found = places(0.0, 30.0, Some(&[0.0]));
        assert!(found.iter().filter(|place| place.exact).count() >= 9);
        assert!(found.iter().all(|place| place.at + LENGTH <= 30.0));
    }

    #[test]
    fn tiny_clips_have_one_sample() {
        assert_eq!(
            places(5.0, 5.2, Some(&[])),
            [Place {
                at: 5.0,
                exact: true
            }]
        );
        assert_eq!(count(2.0), 1);
        assert_eq!(count(1e6), 10);
    }

    #[test]
    fn key_frames_count_once_in_a_while() {
        let packet = |bytes, key| Packet {
            at: 0.0,
            bytes,
            key,
        };
        let packets = [
            packet(50_000.0, true),
            packet(1000.0, false),
            packet(1000.0, false),
        ];
        // 60 pictures of 1000 bytes, and a fifth of a key frame, less what it replaces.
        assert!((rate(&packets, 60.0) - 8.0 * (59.8 + 10.0)).abs() < 0.01);
        assert_eq!(rate(&[], 60.0), 0.0);
    }

    #[test]
    fn packets_are_read() {
        let text = "#tb 0: 1/60\n#tb 1: 1/30\n0, 0, 60, 1, 500, 0x1\n1, 0, 30, 1, 70, 0x1, F=0x0\nnonsense\n";
        let packets = Packets::read(text, 2);
        assert_eq!(
            packets.streams[0],
            [Packet {
                at: 1.0,
                bytes: 500.0,
                key: true
            }]
        );
        assert!(!packets.streams[1][0].key);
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
