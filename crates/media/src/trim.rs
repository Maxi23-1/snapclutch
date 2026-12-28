//! Clips that were only trimmed, without the editor.

use crate::encoders::Control;
use crate::probe::{probe, Info, VideoInfo};
use crate::run::{self, Args, Progress, Unfinished};
use crate::video::{self, Look, Scaling, Way};
use crate::{Cancel, Ffmpeg, MediaError, Output, Result};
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

/// Kilobits per second for every sound that is encoded without a limit for the size.
const SOUND_RATE: u32 = 192;

/// Keeps peaks below the loudest that a file can hold, without changing anything else.
const CALM: &str = "alimiter=limit=0.97:level=0:latency=1";

/// Sound with at least this many kilobits per second needs no careful encoder.
const PLENTY: u32 = 160;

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
    let info = probe(ffmpeg, &cut.path)?;
    let length = cut.length();
    if length <= 0.0 {
        return Err(MediaError::Other("the cut is empty".into()));
    }
    let Some(video) = &info.video else {
        return Err(MediaError::Unsupported("it has no pictures".into()));
    };
    let look = Look::of(video, output.height, output.fps);
    let mut report = |at: Progress| {
        progress((at.at / length).clamp(0.0, 1.0) as f32);
        Ok(())
    };
    if can_copy(ffmpeg, cut, output, video, &look) {
        let copied = copy(
            ffmpeg,
            cut,
            &info,
            SOUND_RATE,
            to,
            cancel,
            &mut report,
            None,
        );
        // A stream that MP4 cannot hold is no reason to give up.
        if !matches!(
            copied,
            Err(MediaError::Other(_) | MediaError::Unsupported(_))
        ) {
            return copied;
        }
    }
    let file = Unfinished::next_to(to)?;
    let sounds = Sounds::of(cut, &info, 0, true);
    let arguments = |way: Way| {
        let mut args = way.decoder(video);
        args.input(&cut.path, cut.from, Some(length));
        args.pair("-map", format!("0:{}", video.stream));
        args.pair("-vf", way.filters(video, &look));
        args.join(way.encoder(output.effort, Control::Quality(output.quality), look.fps()));
        args.join(sounds.arguments(SOUND_RATE));
        args.join(ending(&file.path));
        args
    };
    let ways = video::ways(ffmpeg, output.codec, video, &look, Scaling::Sharp);
    let way = video::encode(ffmpeg, &ways, video, cancel, &arguments, &mut report)?;
    Ok(Done {
        bytes: file.finish()?,
        path: to.to_owned(),
        duration: length,
        width: look.width,
        height: look.height,
        fps: look.fps(),
        codec: way.encoder.codec,
        encoder: Some(way.encoder.kind),
        quality: None,
    })
}

/// The end of every call that writes an MP4 for other people.
pub(crate) fn ending(to: &Path) -> Args {
    let mut args = Args::new();
    // The table goes to the front, so that chats can start to play before all of it is there.
    args.add("-map_metadata -1 -map_chapters -1 -movflags +faststart -f mp4");
    args.path(to);
    args
}

pub(crate) fn can_copy(
    ffmpeg: &Ffmpeg,
    cut: &Cut,
    output: &Output,
    video: &VideoInfo,
    look: &Look,
) -> bool {
    let same = look.rate == video.rate && look.lines() + 1 >= video.width.min(video.height);
    output.quality >= 100.0
        && video.known_codec() == Some(output.codec)
        && same
        && (!cut.exact || starts_at_key(ffmpeg, cut, video))
}

/// Whether there is a key frame where the cut starts.
fn starts_at_key(ffmpeg: &Ffmpeg, cut: &Cut, video: &VideoInfo) -> bool {
    cut.from <= 0.0
        || key_before(ffmpeg, &cut.path, video, cut.from)
            .is_some_and(|key| (cut.from - key).abs() < 0.5 / video.fps)
}

/// The time of the last key frame that is not after `at`.
fn key_before(ffmpeg: &Ffmpeg, path: &Path, video: &VideoInfo, at: f64) -> Option<f64> {
    let mut args = Args::new();
    args.add("-an -sn -dn -copyts -noaccurate_seek");
    args.input(path, at, None);
    args.pair("-map", format!("0:{}", video.stream));
    args.add("-c copy -frames:v 1 -f framecrc pipe:1");
    let text = run::output(ffmpeg, &args, &Cancel::default()).ok()?;
    first_time(&String::from_utf8_lossy(&text))
}

/// Reads the time of the first packet out of the `framecrc` format.
fn first_time(text: &str) -> Option<f64> {
    let base = text.lines().find_map(|line| line.strip_prefix("#tb 0: "))?;
    let (number, by) = base.trim().split_once('/')?;
    let packet = text.lines().find(|line| !line.starts_with('#'))?;
    let time: f64 = packet.split(',').nth(2)?.trim().parse().ok()?;
    Some(time * number.parse::<f64>().ok()? / by.parse::<f64>().ok()?)
}

/// Copies the pictures and does with the sound what is needed. It fails if the file is larger than `limit`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn copy(
    ffmpeg: &Ffmpeg,
    cut: &Cut,
    info: &Info,
    sound_rate: u32,
    to: &Path,
    cancel: &Cancel,
    report: &mut dyn FnMut(Progress) -> Result<()>,
    limit: Option<u64>,
) -> Result<Done> {
    let video = info.video.as_ref().expect("only videos are cut");
    let file = Unfinished::next_to(to)?;
    let mut args = Args::new();
    args.input(&cut.path, cut.from, Some(cut.length()));
    args.pair("-map", format!("0:{}", video.stream))
        .add("-c:v copy");
    if video.codec == "hevc" {
        args.add("-tag:v hvc1");
    }
    args.join(Sounds::of(cut, info, 0, true).arguments(sound_rate));
    args.join(ending(&file.path));
    run::convert(ffmpeg, &args, cancel, report)?;
    if limit
        .is_some_and(|limit| std::fs::metadata(&file.path).map_or(true, |data| data.len() > limit))
    {
        return Err(MediaError::Other("it is too large".into()));
    }
    Ok(Done {
        bytes: file.finish()?,
        path: to.to_owned(),
        duration: cut.length(),
        width: video.width,
        height: video.height,
        fps: video.fps,
        codec: video.known_codec().unwrap_or_default(),
        encoder: None,
        quality: Some(100.0),
    })
}

/// One track of the result.
#[derive(Clone, Debug, PartialEq)]
enum Track {
    Copy(u32),
    Filtered(String),
}

/// How the sounds of a cut become the tracks of the result.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Sounds {
    input: usize,
    tracks: Vec<(Track, String)>,
    graph: String,
}

impl Sounds {
    /// `input` is the number of the file among the inputs. With `copy`, sound that is not changed is not
    /// encoded again.
    pub fn of(cut: &Cut, info: &Info, input: usize, copy: bool) -> Self {
        let heard: Vec<_> = cut
            .sounds
            .iter()
            .filter(|mix| mix.volume > 0.0)
            .filter_map(|mix| {
                let sound = info
                    .sounds
                    .iter()
                    .find(|sound| sound.stream == mix.stream)?;
                let name = sound.name.clone().unwrap_or_default();
                let ready = copy && (mix.volume - 1.0).abs() < 0.001 && sound.codec == "aac";
                Some((*mix, name, ready))
            })
            .collect();
        let mut sounds = Self {
            input,
            ..Default::default()
        };
        if heard.len() > 1 {
            let mut inputs = String::new();
            for (at, (mix, ..)) in heard.iter().enumerate() {
                sounds.graph += &format!("[{input}:a:{}]{}[m{at}];", mix.stream, even(mix.volume));
                inputs += &format!("[m{at}]");
            }
            // Loud moments in several sounds at once would otherwise crackle.
            sounds.graph += &format!(
                "{inputs}amix=inputs={}:normalize=0,{CALM}[mix];",
                heard.len()
            );
            sounds
                .tracks
                .push((Track::Filtered("[mix]".into()), "Mix".into()));
        }
        if heard.len() == 1 || cut.separate {
            for (at, (mix, name, ready)) in heard.into_iter().enumerate() {
                let track = if ready {
                    Track::Copy(mix.stream)
                } else {
                    let label = format!("[t{at}]");
                    let calm = match mix.volume > 1.0 {
                        true => format!(",{CALM}"),
                        false => String::new(),
                    };
                    sounds.graph += &format!(
                        "[{input}:a:{}]{}{calm}{label};",
                        mix.stream,
                        even(mix.volume)
                    );
                    Track::Filtered(label)
                };
                sounds.tracks.push((track, name));
            }
        }
        sounds.graph.pop();
        sounds
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }

    pub fn arguments(&self, rate: u32) -> Args {
        let mut args = Args::new();
        if self.is_empty() {
            args.add("-an");
            return args;
        }
        if !self.graph.is_empty() {
            args.pair("-filter_complex", &self.graph);
        }
        for (at, (track, name)) in self.tracks.iter().enumerate() {
            match track {
                Track::Copy(stream) => {
                    args.pair("-map", format!("{}:a:{stream}", self.input));
                    args.pair(&format!("-c:a:{at}"), "copy");
                }
                Track::Filtered(label) => {
                    args.pair("-map", label);
                    args.pair(&format!("-c:a:{at}"), "aac");
                    args.pair(&format!("-b:a:{at}"), format!("{rate}k"));
                    if rate >= PLENTY {
                        // Twice as quick. Its choices are only worse where bits are short.
                        args.pair(&format!("-aac_coder:a:{at}"), "fast");
                    }
                }
            }
            if !name.is_empty() {
                args.pair(
                    &format!("-metadata:s:a:{at}"),
                    format!("handler_name={name}"),
                );
            }
        }
        args
    }
}

/// Makes a sound stereo at 48 kHz, in step with the pictures and as loud as wanted.
fn even(volume: f32) -> String {
    format!(
        "aresample=48000:async=1:first_pts=0,aformat=sample_fmts=fltp:channel_layouts=stereo,volume={volume:.4}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SoundInfo;

    fn info() -> Info {
        let sound = |stream, name: &str| SoundInfo {
            stream,
            codec: "aac".into(),
            name: Some(name.into()),
            ..Default::default()
        };
        Info {
            sounds: vec![sound(0, "Game"), sound(1, "Mic")],
            ..Default::default()
        }
    }

    fn text(args: &Args) -> String {
        let words: Vec<_> = args.0.iter().map(|word| word.to_string_lossy()).collect();
        words.join(" ")
    }

    #[test]
    fn one_untouched_sound_is_copied() {
        let info = info();
        let mut cut = Cut::whole(Path::new("a.mp4"), &info);
        cut.sounds[1].volume = 0.0;
        let sounds = Sounds::of(&cut, &info, 0, true);
        assert_eq!(
            text(&sounds.arguments(192)),
            "-map 0:a:0 -c:a:0 copy -metadata:s:a:0 handler_name=Game"
        );
        cut.sounds.clear();
        assert_eq!(
            text(&Sounds::of(&cut, &info, 0, true).arguments(192)),
            "-an"
        );
    }

    #[test]
    fn sounds_are_mixed_and_can_stay_apart() {
        let info = info();
        let mut cut = Cut::whole(Path::new("a.mp4"), &info);
        cut.sounds[1].volume = 0.5;
        let sounds = Sounds::of(&cut, &info, 0, true);
        assert_eq!(sounds.tracks.len(), 1);
        assert!(sounds.graph.contains("amix=inputs=2") && !sounds.graph.ends_with(';'));
        cut.separate = true;
        let sounds = Sounds::of(&cut, &info, 0, true);
        let tracks: Vec<_> = sounds
            .tracks
            .iter()
            .map(|(track, _)| track.clone())
            .collect();
        assert_eq!(tracks[1], Track::Copy(0));
        assert_eq!(tracks[2], Track::Filtered("[t1]".into()));
    }

    #[test]
    fn a_single_sound_that_was_made_louder_is_limited() {
        let info = info();
        let mut cut = Cut::whole(Path::new("a.mp4"), &info);
        cut.sounds.pop();
        for (volume, limited) in [(0.5, false), (4.0, true)] {
            cut.sounds[0].volume = volume;
            let sounds = Sounds::of(&cut, &info, 0, true);
            assert_eq!(sounds.graph.contains(CALM), limited, "{volume}");
        }
    }

    #[test]
    fn sounds_that_do_not_exist_are_left_out() {
        let info = info();
        let mut cut = Cut::whole(Path::new("a.mp4"), &info);
        cut.sounds.push(Mix {
            stream: 7,
            volume: 1.0,
        });
        assert_eq!(
            Sounds::of(&cut, &info, 0, true)
                .graph
                .matches("0:a:")
                .count(),
            2
        );
    }

    #[test]
    fn times_of_packets_are_read() {
        let text = "#software: x\n#tb 0: 1/15360\n#media_type 0: video\n0,      60928,      61440,      256,     8605, 0xc0";
        assert_eq!(first_time(text), Some(4.0));
        assert_eq!(first_time("#tb 0: 1/1000\n"), None);
    }
}
