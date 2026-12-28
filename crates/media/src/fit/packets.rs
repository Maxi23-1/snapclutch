//! The sizes of the pictures in a file. The encoder of the recording already found out which moments are hard, and
//! reading that takes a fraction of a second.

use super::index;
use crate::run::{self, Args};
use crate::video::Look;
use crate::{Cancel, Ffmpeg, MediaError, Result, VideoInfo};
use std::path::Path;

/// Up to this length, all pictures of a cut are looked up, in seconds.
const LOOK_UP: f64 = 900.0;
/// Seconds of the shortest part that is worth a process of its own.
const PART: f64 = 3.5;
const MOST_PARTS: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Packet {
    /// Seconds.
    pub at: f64,
    pub bytes: f64,
    pub key: bool,
}

/// Reads what the `framecrc` format says about the packets of each stream.
pub fn read(text: &str, count: usize) -> Vec<Vec<Packet>> {
    let mut bases = vec![1.0; count];
    let mut streams = vec![Vec::new(); count];
    for line in text.lines() {
        if let Some((stream, base)) = line.strip_prefix("#tb ").and_then(|it| it.split_once(": ")) {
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
    streams
}

/// The packets of the pictures between `from` and `to`, sorted by time. None if that would take long.
pub fn of(
    ffmpeg: &Ffmpeg,
    path: &Path,
    video: &VideoInfo,
    (from, to): (f64, f64),
    cancel: &Cancel,
) -> Result<Vec<Packet>> {
    if to - from > LOOK_UP {
        return Ok(Vec::new());
    }
    let mut packets = match index::read(path, video.stream) {
        Some(packets) => packets,
        None => ask(ffmpeg, path, video, (from, to), cancel)?,
    };
    let edge = 0.5 / video.fps;
    packets.retain(|packet| packet.at > from - edge && packet.at < to - edge);
    packets.sort_by(|a, b| a.at.total_cmp(&b.at));
    Ok(packets)
}

/// The same from FFmpeg, which has to read all of the file. Only the times between `from` and `to` are certain.
fn ask(
    ffmpeg: &Ffmpeg,
    path: &Path,
    video: &VideoInfo,
    (from, to): (f64, f64),
    cancel: &Cancel,
) -> Result<Vec<Packet>> {
    let mut args = Args::new();
    args.add("-an -sn -dn -copyts -start_at_zero -noaccurate_seek");
    args.input(path, from, Some(to - from));
    args.pair("-map", format!("0:{}", video.stream));
    args.add("-c copy -copypriorss 1 -f framecrc pipe:1");
    match run::output(ffmpeg, &args, cancel) {
        Err(MediaError::Cancelled) => Err(MediaError::Cancelled),
        // It only helps to be quick.
        Err(_) => Ok(Vec::new()),
        Ok(text) => Ok(read(&String::from_utf8_lossy(&text), 1).swap_remove(0)),
    }
}

/// A stretch of a cut that is encoded on its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    /// Seconds in the file.
    pub at: f64,
    /// Seconds after the start of the cut.
    pub start: f64,
    pub end: f64,
    /// There may be no key frame at the start.
    pub exact: bool,
}

impl Part {
    /// Pictures that it has at this rate. All parts together have what the whole cut would have.
    pub fn pictures(&self, fps: f64) -> u32 {
        ((self.end * fps).round() - (self.start * fps).round()).max(0.0) as u32
    }
}

/// Cuts a stretch into parts that start at key frames, if there are some. Everything before one that starts
/// elsewhere has to be decoded for nothing.
pub fn parts(keys: &[f64], from: f64, to: f64, fps: f64) -> Vec<Part> {
    let length = to - from;
    let count = ((length / PART) as usize).clamp(1, MOST_PARTS);
    let gap = length / count as f64;
    let close = 0.5 / fps;
    let mut starts = vec![(from, !keys.iter().any(|key| (key - from).abs() < close))];
    for index in 1..count {
        let ideal = from + gap * index as f64;
        let near = keys
            .iter()
            .copied()
            .min_by(|a, b| (a - ideal).abs().total_cmp(&(b - ideal).abs()))
            .filter(|key| (key - ideal).abs() <= gap * 0.75);
        // On a picture, so that no part begins between two of them.
        let grid = from + ((ideal - from) * fps).round() / fps;
        let (at, exact) = near.map_or((grid, true), |key| (key, false));
        let last = starts.last().map_or(from, |(at, _)| *at);
        if at > last + PART * 0.3 && at < to - PART * 0.2 {
            starts.push((at, exact));
        }
    }
    let ends = starts.iter().skip(1).map(|(at, _)| *at).chain([to]);
    starts
        .iter()
        .zip(ends)
        .map(|(&(at, exact), end)| Part {
            at,
            start: at - from,
            end: end - from,
            exact,
        })
        .collect()
}

/// How many bytes `sizes` have in each part. `sizes` are times in the file and the bytes from there on.
pub fn shares(sizes: &[(f64, f64)], parts: &[Part], fps: f64) -> Vec<f64> {
    let edge = 0.5 / fps;
    parts
        .iter()
        .map(|part| {
            let range = part.at - edge..part.at + (part.end - part.start) - edge;
            let sum: f64 = sizes
                .iter()
                .filter(|(at, _)| range.contains(at))
                .map(|(_, bytes)| bytes)
                .sum();
            match sum > 0.0 {
                true => sum,
                // Without knowledge, all moments are the same.
                false => (part.end - part.start) * 1000.0,
            }
        })
        .collect()
}

/// Moments that were hard for the recorder are not as much harder for the final encoder. Without this, a quarter more
/// of the parts had to be made again.
pub fn calmer(shares: &[f64], parts: &[Part]) -> Vec<f64> {
    let each = shares.iter().zip(parts);
    each.map(|(share, part)| {
        let seconds = (part.end - part.start).max(1e-3);
        (share / seconds).powf(0.75) * seconds
    })
    .collect()
}

/// Kilobits per second of the pictures at the usual level, out of those of the recording: `exp(2.22) * rate^0.58` for
/// 1080p60. That was right to a seventh for 13 recordings of games, which is enough to begin.
const BEFORE: (f64, f64) = (2.22, 0.58);

/// Guesses without looking at a single picture what a stretch of the recording takes at the usual level.
pub fn usual_rate(packets: &[Packet], seconds: f64, look: &Look) -> f64 {
    let bytes: f64 = packets.iter().map(|packet| packet.bytes).sum();
    let before = bytes * 0.008 / seconds.max(1e-3);
    let size =
        f64::from(look.width) * f64::from(look.height) * look.fps() / (1920.0 * 1080.0 * 60.0);
    (BEFORE.0 + BEFORE.1 * (before / size).max(1.0).ln()).exp() * size
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn harder_recordings_need_more() {
        let look = Look {
            width: 1920,
            height: 1080,
            rate: (60, 1),
        };
        let rate = |bytes| {
            let packet = Packet {
                at: 0.0,
                bytes,
                key: true,
            };
            usual_rate(&[packet], 1.0, &look)
        };
        // 48 and 12 megabits per second.
        assert!((4700.0..4900.0).contains(&rate(6e6)), "{}", rate(6e6));
        assert!((2.0..2.5).contains(&(rate(6e6) / rate(1.5e6))));
    }

    #[test]
    fn packets_are_read() {
        let text = "#tb 0: 1/60\n#tb 1: 1/30\n0, 0, 60, 1, 500, 0x1\n1, 0, 30, 1, 70, 0x1, F=0x0\nnonsense\n";
        let streams = read(text, 2);
        assert_eq!(
            streams[0],
            [Packet {
                at: 1.0,
                bytes: 500.0,
                key: true
            }]
        );
        assert!(!streams[1][0].key);
    }

    #[test]
    #[ignore = "needs FFmpeg"]
    fn the_index_says_the_same_as_ffmpeg() {
        let path =
            std::env::var_os("SNAPCLUTCH_FFMPEG").expect("SNAPCLUTCH_FFMPEG has to name an FFmpeg");
        let ffmpeg = Ffmpeg { path: path.into() };
        let file =
            std::env::temp_dir().join(format!("snapclutch-packets-{}.mp4", std::process::id()));
        let mut args = Args::new();
        args.add("-f lavfi -i sine=d=5 -f lavfi -i testsrc2=s=320x180:r=60:d=5 -c:v libx264 -g 50 -bf 3 -map 0 -map 1");
        run::output(&ffmpeg, args.path(&file), &Cancel::default()).unwrap();
        let video = crate::probe(&ffmpeg, &file).unwrap().video.unwrap();
        assert_eq!(video.stream, 1);
        let mut own = index::read(&file, 1).unwrap();
        let mut theirs = ask(&ffmpeg, &file, &video, (0.0, 5.0), &Cancel::default()).unwrap();
        std::fs::remove_file(file).unwrap();
        for packets in [&mut own, &mut theirs] {
            packets.sort_by(|a, b| a.at.total_cmp(&b.at));
        }
        assert_eq!(own.len(), 300);
        for (a, b) in own.iter().zip(&theirs) {
            assert!((a.at - b.at).abs() < 1e-6 && a.key == b.key, "{a:?} {b:?}");
            // FFmpeg may add a few bytes in front of a key frame.
            assert!((a.bytes - b.bytes).abs() < 100.0, "{a:?} {b:?}");
        }
    }

    #[test]
    fn parts_cover_the_cut_and_start_at_key_frames() {
        let keys: Vec<f64> = (0..200).map(|key| f64::from(key) * 250.0 / 60.0).collect();
        for (from, to) in [
            (0.0, 30.0),
            (5.0, 35.0),
            (12.5, 15.0),
            (0.0, 700.0),
            (3.3, 3.4),
        ] {
            for keys in [&keys[..], &keys[..1], &[]] {
                let parts = parts(keys, from, to, 60.0);
                assert_eq!(parts[0].at, from);
                assert!((parts.last().unwrap().end - (to - from)).abs() < 1e-9);
                assert!(parts
                    .windows(2)
                    .all(|pair| pair[0].end == pair[1].start && pair[0].end > pair[0].start));
                for fps in [60.0, 30.0, 23.976] {
                    let sum: u32 = parts.iter().map(|part| part.pictures(fps)).sum();
                    assert_eq!(sum, ((to - from) * fps).round() as u32);
                }
                if keys.len() > 1 {
                    assert!(parts[1..].iter().all(|part| !part.exact));
                }
            }
        }
        assert!(!parts(&keys, 0.0, 30.0, 60.0)[0].exact && parts(&keys, 1.0, 30.0, 60.0)[0].exact);
        assert_eq!(parts(&keys, 0.0, 30.0, 60.0).len(), 7);
    }

    #[test]
    fn every_picture_counts_for_one_part() {
        let parts = parts(&[0.0, 4.0], 0.0, 8.0, 1.0);
        let sizes: Vec<_> = (0..10).map(|at| (f64::from(at), 1.0)).collect();
        assert_eq!(shares(&sizes, &parts, 1.0), [4.0, 4.0]);
        assert_eq!(shares(&[], &parts, 1.0), [4000.0, 4000.0]);
    }
}
