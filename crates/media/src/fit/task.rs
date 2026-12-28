//! Everything that is known about one job, and what follows from it.

use super::analysis;
use super::budget;
use super::measure::{self, Source, CARD_GAIN};
use super::search::{Choice, Range, Search};
use super::split;
use super::{FitPlan, Output};
use crate::probe::{Info, VideoInfo};
use crate::run::{self, Args, Unfinished};
use crate::sound::extract_sound;
use crate::trim::{self, Cut, Done, Sounds};
use crate::video::{self, Look, Route, Scaling, Way};
use crate::{Cancel, Ffmpeg, MediaError, Result};
use snapclutch_core::{Codec, Effort, ExportSettings};
use std::path::Path;

/// How wrong a guess of the quality can be.
const DOUBT: f64 = 8.0;

/// Sound that is ready to be joined with the pictures.
pub struct Track {
    pub file: Option<Unfinished>,
    pub bytes: u64,
    pub rate: u32,
}

/// Everything that is known about one job.
pub struct Task<'a> {
    pub ffmpeg: &'a Ffmpeg,
    pub cancel: &'a Cancel,
    pub cut: &'a Cut,
    pub info: &'a Info,
    pub video: &'a VideoInfo,
    pub output: &'a Output,
    pub floor: f64,
    /// Bytes that a file may have at most.
    pub limit: u64,
    /// The largest size and the highest rate that make sense.
    pub top: Look,
    /// How it would be encoded.
    pub ways: Vec<Way>,
    pub heard: bool,
}

impl<'a> Task<'a> {
    pub fn new(
        ffmpeg: &'a Ffmpeg,
        cut: &'a Cut,
        info: &'a Info,
        output: &'a Output,
        settings: &ExportSettings,
        cancel: &'a Cancel,
    ) -> Result<Self> {
        let Some(video) = &info.video else {
            return Err(MediaError::Unsupported("it has no pictures".into()));
        };
        if cut.length() <= 0.0 {
            return Err(MediaError::Other("the cut is empty".into()));
        }
        let Some(target) = output.target_mb else {
            return Err(MediaError::Other("there is no size to fit into".into()));
        };
        // More than 60 pictures per second do not survive in a chat anyway.
        let fps = match output.fps {
            0 => 60,
            fps => fps.min(60),
        };
        let top = Look::of(video, output.height, fps);
        let mut ways = video::ways(ffmpeg, output.codec, video, &top, Scaling::Sharp);
        if output.effort == Effort::Best {
            let software: Vec<_> = ways
                .iter()
                .copied()
                .filter(|way| !way.encoder.hardware())
                .collect();
            // If only the card makes this codec, the card it is.
            if software.iter().any(|way| way.encoder.codec == output.codec) {
                ways = software;
            }
        }
        Ok(Self {
            ffmpeg,
            cancel,
            cut,
            info,
            video,
            output,
            floor: settings.floor.into(),
            limit: budget::limit(target, settings.margin),
            top,
            ways,
            heard: !Sounds::of(cut, info, 0, false).is_empty(),
        })
    }

    pub fn range(&self) -> Range {
        Range {
            lines: self.top.lines(),
            view: measure::VIEW.min(self.top.lines()),
            rounds: match self.output.effort {
                Effort::Fast => 1,
                Effort::Balanced | Effort::Best => 2,
            },
            halves: self.top.fps() >= 47.0,
        }
    }

    /// Bytes of the source for this cut, on average.
    pub fn source_bytes(&self) -> f64 {
        self.info.bytes as f64 * self.cut.length() / self.info.duration.max(0.01)
    }

    /// Kilobits per second of the pictures in the source.
    pub fn source_rate(&self) -> f64 {
        let all = self.info.bytes as f64 * 8.0 / 1000.0 / self.info.duration.max(0.01);
        self.video.bitrate.map_or(all, f64::from)
    }

    pub fn may_copy(&self, cut: &Cut) -> bool {
        let copies = Output {
            quality: 100.0,
            ..self.output.clone()
        };
        let allowed = Look::of(self.video, self.output.height, self.output.fps);
        trim::can_copy(self.ffmpeg, cut, &copies, self.video, &allowed)
    }

    /// The plan if the cut fits as it is.
    pub fn copied(&self) -> Option<FitPlan> {
        let bytes = self.source_bytes();
        (self.may_copy(self.cut) && bytes <= self.limit as f64).then(|| FitPlan {
            fits: true,
            target_bytes: self.limit,
            minimum_bytes: bytes as u64,
            parts: 1,
            height: self.top.lines(),
            fps: self.top.fps().round() as u32,
            bitrate: self.source_rate() as u32,
            quality: 100.0,
        })
    }

    /// Clips that already fit are not encoded again.
    pub fn copy(&self, to: &Path) -> Result<Option<Done>> {
        // Averages can be wrong for a part of a clip, and trying is quick.
        if self.source_bytes() > self.limit as f64 * 1.3 || !self.may_copy(self.cut) {
            return Ok(None);
        }
        let rate = self.sound_rate().max(128);
        let made = trim::copy(
            self.ffmpeg,
            self.cut,
            self.info,
            rate,
            to,
            self.cancel,
            &mut |_| Ok(()),
            Some(self.limit),
        );
        match made {
            Ok(done) => Ok(Some(done)),
            Err(MediaError::Other(_) | MediaError::Unsupported(_)) => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub fn sound_rate(&self) -> u32 {
        self.sound_rate_for(self.cut.length())
    }

    pub fn sound_rate_for(&self, length: f64) -> u32 {
        budget::sound_rate(self.limit as f64 * 8.0 / 1000.0 / length.max(0.1))
    }

    /// What the sound of the whole cut will take, before it exists.
    pub fn sound_bytes(&self, rate: u32) -> u64 {
        match self.heard {
            true => (f64::from(rate) * 125.0 * self.cut.length()) as u64,
            false => 0,
        }
    }

    pub fn sound(&self, cut: &Cut, rate: u32, to: &Path, cancel: &Cancel) -> Result<Track> {
        let mut track = Track {
            file: None,
            bytes: 0,
            rate,
        };
        if !self.heard {
            return Ok(track);
        }
        // Only the mix. Tracks that nobody hears in a chat would only take room.
        let cut = Cut {
            separate: false,
            ..cut.clone()
        };
        let mut args = Args::new();
        args.add("-vn -sn -dn")
            .input(&cut.path, cut.from, Some(cut.length()));
        args.join(Sounds::of(&cut, self.info, 0, false).arguments(rate));
        if rate < 64 {
            // Two channels in so few bits sound like water.
            args.add("-ac 1");
        }
        let file = Unfinished::next_to(&to.with_extension("m4a"))?;
        args.add("-f mp4").path(&file.path);
        run::output(self.ffmpeg, &args, cancel)?;
        track.bytes = std::fs::metadata(&file.path)?.len();
        track.file = Some(file);
        Ok(track)
    }

    /// Tries encodings while somebody waits for the answer.
    pub fn samples(&self, source: Source) -> measure::Samples<'a> {
        let card = analysis::card(self.ffmpeg);
        measure::Samples::new(self.ffmpeg, self.cancel, self.video, source, self.top, card)
    }

    /// The ways that can make pictures of this size. The scalers of the cards are not good enough, see `video.rs`.
    pub fn ways_to(&self, look: &Look) -> Vec<Way> {
        let same = (look.width, look.height) == (self.video.width, self.video.height);
        let ways = self.ways.iter().copied();
        ways.filter(|way| same || way.route == Route::Memory)
            .collect()
    }

    /// How many bits the cheap encoder of the samples needs for what the real one makes out of one. Measured on
    /// recordings of games.
    pub fn gain(&self) -> f64 {
        let encoder = self.ways[0].encoder;
        let codec = match (encoder.codec, encoder.has_levels()) {
            (Codec::H264, _) => 1.0,
            (Codec::Hevc, true) => 1.1,
            (Codec::Hevc, false) => 1.3,
            (Codec::Av1, _) => 1.5,
        };
        let effort = match (encoder.hardware(), self.output.effort) {
            (false, Effort::Fast) => 1.15,
            (false, Effort::Balanced) => 1.45,
            (false, Effort::Best) => 1.5,
            (true, Effort::Fast) if encoder.has_levels() => CARD_GAIN * 0.85,
            (true, _) => CARD_GAIN,
        };
        codec * effort
    }

    /// Kilobits per second that are left for the pictures.
    pub fn room(&self, sound_bytes: u64) -> f64 {
        budget::picture_rate(self.limit, self.cut.length(), self.top.fps(), sound_bytes)
    }

    /// The best choice for what is left after the sound.
    pub fn choose(&self, search: &mut Search, sound_bytes: u64) -> Result<Choice> {
        let rate = self.room(sound_bytes) * self.gain();
        // The first trials are good enough, unless it is so close that the answer depends on it.
        let choice = search.guess(rate);
        let close = (choice.quality - self.floor).abs() < DOUBT;
        match search.is_free() || close || self.output.effort == Effort::Best {
            true => search.best(rate),
            false => Ok(choice),
        }
    }

    /// The best choice for what is left after the sound, and what to tell the user about it.
    pub fn plan(&self, search: &mut Search, sound_bytes: u64) -> Result<(Choice, FitPlan)> {
        let length = self.cut.length();
        let fps = self.top.fps();
        let room = self.room(sound_bytes);
        let choice = self.choose(search, sound_bytes)?;
        let fits = room > 0.0 && choice.quality >= self.floor;
        let lowest = search.lowest(
            room.max(1.0) * self.gain(),
            choice.quality,
            self.floor.clamp(5.0, 95.0),
        )? / self.gain();
        // Below its smallest rate sound does not get any smaller either.
        let tiny = self.sound_bytes(budget::sound_rate(0.0)).min(sound_bytes);
        let least = lowest * 125.0 * length
            + tiny as f64
            + budget::container(length, fps, self.heard) as f64;
        let share = self.limit as f64 / self.output.target_mb.map_or(1.0, f64::from) / 1e6;
        let parts = match fits {
            true => 1,
            false => (least / self.limit.max(1) as f64 * 1.04)
                .ceil()
                .clamp(2.0, 9999.0) as u32,
        };
        let look = self.look(&choice);
        let plan = FitPlan {
            fits,
            target_bytes: self.limit,
            minimum_bytes: (least / share.max(0.5)) as u64,
            parts,
            height: look.lines(),
            fps: look.fps().round() as u32,
            bitrate: room.min(self.ceiling()) as u32,
            quality: choice.quality as f32,
        };
        Ok((choice, plan))
    }

    /// More bits than this cannot make it look better than the source.
    pub fn ceiling(&self) -> f64 {
        let old = self.video.codec == "h264" || self.output.codec != Codec::H264;
        self.source_rate() * if old { 1.3 } else { 2.0 }
    }

    pub fn look(&self, choice: &Choice) -> Look {
        let size = Look::of(self.video, choice.lines, 0);
        let (over, under) = self.top.rate;
        Look {
            rate: (over, if choice.half { under * 2 } else { under }),
            ..size
        }
    }

    /// Cuts at moments where nobody minds.
    pub fn parts(&self, plan: &FitPlan) -> Result<Vec<Cut>> {
        let length = self.cut.length();
        let share = self.limit as f64 / self.output.target_mb.map_or(1.0, f64::from) / 1e6;
        let longest = length * self.limit as f64 / (plan.minimum_bytes as f64 * share).max(1.0);
        let moments = self.moments(length, longest)?;
        let mut edges = vec![self.cut.from];
        edges.extend(
            split::cuts(length, longest, &moments)
                .iter()
                .map(|at| self.cut.from + at),
        );
        edges.push(self.cut.to);
        Ok(edges
            .windows(2)
            .map(|pair| Cut {
                from: pair[0],
                to: pair[1],
                ..self.cut.clone()
            })
            .collect())
    }

    pub fn moments(&self, length: f64, longest: f64) -> Result<split::Moments> {
        let mut moments = split::Moments::default();
        let (from, to) = (self.cut.from, self.cut.to);
        for mix in self.cut.sounds.iter().filter(|mix| mix.volume > 0.0) {
            let window = (split::STEP * 96_000.0) as usize;
            let (mut sum, mut count, mut at) = (0.0f32, 0, 0);
            let loudness = &mut moments.loudness;
            let result = extract_sound(
                self.ffmpeg,
                &self.cut.path,
                mix.stream,
                from,
                Some(to),
                self.cancel,
                &mut |samples| {
                    for sample in samples {
                        sum += sample * sample;
                        count += 1;
                        if count == window {
                            if loudness.len() <= at {
                                loudness.push(0.0);
                            }
                            loudness[at] += (sum / window as f32).sqrt() * mix.volume;
                            (sum, count) = (0.0, 0);
                            at += 1;
                        }
                    }
                    Ok(())
                },
            );
            if result == Err(MediaError::Cancelled) {
                return Err(MediaError::Cancelled);
            }
        }
        // Looking for new scenes means decoding, so only the places where a cut could be are searched.
        let parts = split::cuts(length, longest, &split::Moments::default());
        for ideal in parts.iter().take(12) {
            let start = (ideal - 5.0).max(0.0);
            let mut args = Args::new();
            args.add("-an -sn -dn")
                .input(&self.cut.path, from + start, Some(10.0));
            args.pair("-map", format!("0:{}", self.video.stream));
            args.pair(
                "-vf",
                "scale=160:-2:flags=fast_bilinear,select='gt(scene,0.35)',showinfo",
            );
            args.add("-f null -");
            let log = run::stream(self.ffmpeg, &args, self.cancel, &mut |_| Ok(()))?;
            let times = log
                .lines()
                .filter_map(|line| line.split_once("pts_time:"))
                .filter_map(|(_, rest)| rest.split_whitespace().next()?.parse::<f64>().ok());
            moments.scenes.extend(times.map(|time| start + time));
        }
        Ok(moments)
    }
}
