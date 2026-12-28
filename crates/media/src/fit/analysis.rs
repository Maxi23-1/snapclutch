//! What is known about a clip before anybody wants a copy of it.
//!
//! It is made once, in the background, and answers every question about sizes without running anything: how good a
//! cut would look in so many megabytes, and how many bytes each moment of it needs.

use super::measure::{self, Samples, Source, CARD_GAIN, LEVEL_SHIFT};
use super::pace;
use super::packets::{self, Packet};
use super::search::{self, Meter, Reading, Trial};
use crate::encoders::{self, Control, Encoder};
use crate::probe::{probe, Info};
use crate::run;
use crate::trim::Cut;
use crate::video::{self, Look, Scaling};
use crate::{Cancel, Ffmpeg, MediaError, Result};
use serde::{Deserialize, Serialize};
use snapclutch_core::{Codec, Effort};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::UNIX_EPOCH;

/// Changes when old files say something else than they should.
const VERSION: u32 = 1;
/// Longer clips are only sampled, in seconds. The rest would take minutes for something that few people want.
const LONGEST: f64 = 300.0;
/// Quantizers of the trials.
const LEVELS: [f64; 3] = [24.0, 32.0, 40.0];
/// The most trials that one process makes. Cards allow only a few videos at once, and the recorder needs one.
const TOGETHER: usize = 3;

/// Which file it was. Clips can be trimmed in place.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stamp {
    path: PathBuf,
    bytes: u64,
    /// Milliseconds since 1970.
    changed: u64,
}

impl Stamp {
    fn of(path: &Path) -> Self {
        let data = std::fs::metadata(path).ok();
        let changed = data
            .as_ref()
            .and_then(|data| data.modified().ok())
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok());
        Self {
            path: path.to_owned(),
            bytes: data.map_or(0, |data| data.len()),
            changed: changed.map_or(0, |time| time.as_millis() as u64),
        }
    }

    /// The name does not matter, because clips can be renamed.
    fn fits(&self, other: &Self) -> bool {
        (self.bytes, self.changed) == (other.bytes, other.changed)
    }
}

/// Everything that is needed to fit a clip, or any cut of it, into a size. It is a few kilobytes as JSON.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Analysis {
    version: u32,
    pub(super) stamp: Stamp,
    pub(super) info: Info,
    /// Seconds in the file that it knows.
    from: f64,
    to: f64,
    /// Shorter side of the largest trial.
    lines: u32,
    /// Seconds of the key frames in the file. Parts can start there.
    keys: Vec<f64>,
    /// Seconds in the file, and the bytes that it takes from there on until the next one.
    sizes: Vec<(f64, f64)>,
    /// The sizes are of an encoding like the final one, and not of the recording. Then a part of the clip is known
    /// almost exactly before it is made.
    pub(super) exact: bool,
    movement: f64,
    /// It could compare pictures. Otherwise only the rates are true.
    seen: bool,
    /// The rates are for all that it knows.
    trials: Vec<(Trial, Reading)>,
}

impl Analysis {
    /// Reads one that was saved, if it still belongs to this file.
    pub fn load(file: &Path, clip: &Path) -> Option<Self> {
        let analysis: Self = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
        analysis.belongs_to(clip).then_some(analysis)
    }

    pub fn save(&self, file: &Path) -> Result<()> {
        let text =
            serde_json::to_vec(self).map_err(|error| MediaError::Other(error.to_string()))?;
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        Ok(std::fs::write(file, text)?)
    }

    /// Whether the clip is still the one that was looked at.
    pub fn belongs_to(&self, clip: &Path) -> bool {
        self.version == VERSION && self.stamp.fits(&Stamp::of(clip))
    }

    /// Whether it knows all of this cut.
    pub(super) fn covers(&self, cut: &Cut) -> bool {
        self.from <= cut.from + 0.05 && self.to >= cut.to - 0.05
    }

    pub(super) fn keys(&self) -> &[f64] {
        &self.keys
    }

    /// Bytes that it takes between two moments, compared with other moments.
    pub(super) fn bytes(&self, from: f64, to: f64) -> f64 {
        let ends = self.sizes.iter().skip(1).map(|(at, _)| *at);
        let sizes = self.sizes.iter().zip(ends.chain([self.to]));
        sizes
            .map(|(&(start, bytes), end)| {
                let shared = to.min(end) - from.max(start);
                bytes * (shared / (end - start).max(1e-3)).clamp(0.0, 1.0)
            })
            .sum()
    }

    /// How hard this cut is, next to all that it knows.
    fn hardness(&self, cut: &Cut) -> f64 {
        let own = self.bytes(cut.from, cut.to) / cut.length().max(1e-3);
        let all = self.bytes(self.from, self.to) / (self.to - self.from).max(1e-3);
        match own > 0.0 && all > 0.0 {
            true => own / all,
            false => 1.0,
        }
    }

    /// Answers trials for a cut out of what is known.
    pub(super) fn meter(&self, cut: &Cut) -> Remembered<'_> {
        Remembered {
            analysis: self,
            hardness: self.hardness(cut),
        }
    }
}

/// Answers without running anything.
pub(super) struct Remembered<'a> {
    analysis: &'a Analysis,
    hardness: f64,
}

impl Remembered<'_> {
    /// What lies between the trials follows the usual curves.
    fn reading(&self, trial: &Trial) -> Reading {
        let all = &self.analysis.trials;
        let place = f64::from(trial.lines).ln();
        // For one size: the logarithm of the rate and the place on the S-curve.
        let at = |lines: u32, half: bool| -> Option<(f64, f64)> {
            let mut same: Vec<_> = all
                .iter()
                .filter(|(known, _)| known.lines == lines && known.half == half)
                .map(|(known, reading)| {
                    let rate = reading.rate.max(0.1).ln();
                    (known.level, rate, search::odds(reading.score))
                })
                .collect();
            same.sort_by(|a, b| a.0.total_cmp(&b.0));
            let next = same
                .iter()
                .position(|known| known.0 >= trial.level)
                .unwrap_or(same.len().saturating_sub(1));
            let (a, b) = (same.get(next.saturating_sub(1))?, same.get(next)?);
            let (a, b) = match same.len() {
                1 => (a, a),
                _ if next == 0 => (&same[0], &same[1]),
                _ => (a, b),
            };
            if a.0 == b.0 {
                // Small pictures stay blurred, however many bits they get.
                let view = measure::VIEW.min(self.analysis.lines);
                let usual = |level| search::odds(search::usual(level, lines, view));
                let steps = trial.level - a.0;
                return Some((
                    a.1 - pace::SLOPE * steps,
                    a.2 + usual(trial.level) - usual(a.0),
                ));
            }
            let share = (trial.level - a.0) / (b.0 - a.0);
            Some((a.1 + (b.1 - a.1) * share, a.2 + (b.2 - a.2) * share))
        };
        let mut sizes: Vec<u32> = all.iter().map(|(known, _)| known.lines).collect();
        sizes.sort_unstable();
        sizes.dedup();
        let whole: Vec<_> = sizes
            .iter()
            .filter_map(|&lines| Some((f64::from(lines).ln(), at(lines, false)?)))
            .collect();
        let next = whole
            .iter()
            .position(|(lines, _)| *lines >= place)
            .unwrap_or(whole.len().saturating_sub(1));
        let (mut rate, mut odds) = match (whole.get(next.max(1) - 1), whole.get(next.max(1))) {
            (Some(a), Some(b)) => {
                let share = (place - a.0) / (b.0 - a.0);
                let mix = |a: f64, b: f64| a + (b - a) * share;
                (mix(a.1 .0, b.1 .0), mix(a.1 .1, b.1 .1))
            }
            (Some(a), None) => a.1,
            _ => (0.0, 0.0),
        };
        if trial.half {
            // Halves were tried at few sizes. What they change hardly depends on it.
            let changes: Vec<_> = sizes
                .iter()
                .filter_map(|&lines| {
                    let (whole, half) = (at(lines, false)?, at(lines, true)?);
                    let far = (f64::from(lines).ln() - place).abs();
                    Some((far, half.0 - whole.0, half.1 - whole.1))
                })
                .collect();
            let near = changes.iter().min_by(|a, b| a.0.total_cmp(&b.0));
            rate += near.map_or(-0.4, |near| near.1);
            odds += near.map_or(0.0, |near| near.2);
        }
        Reading {
            rate: rate.exp() * self.hardness,
            score: search::score_of(odds),
        }
    }
}

impl Meter for Remembered<'_> {
    fn rates(&mut self, trials: &[Trial]) -> Result<Vec<f64>> {
        Ok(trials
            .iter()
            .map(|trial| self.reading(trial).rate)
            .collect())
    }

    fn readings(&mut self, trials: &[Trial]) -> Result<Option<Vec<Reading>>> {
        if !self.analysis.seen {
            return Ok(None);
        }
        Ok(Some(
            trials.iter().map(|trial| self.reading(trial)).collect(),
        ))
    }

    fn movement(&self) -> f64 {
        self.analysis.movement
    }

    fn is_free(&self) -> bool {
        true
    }
}

/// Learns all about a clip, so that [`plan`](super::plan) and [`fit`](super::fit) do not have to. This takes about a
/// third of the length of the clip on a graphics card, at the lowest priority, so do it while no game runs.
pub fn analyse(ffmpeg: &Ffmpeg, path: &Path, cancel: &Cancel) -> Result<Analysis> {
    let _quiet = run::Quiet::start();
    let info = info(ffmpeg, path)?;
    let cut = Cut::whole(path, &info);
    learn(ffmpeg, &cut, info, None, cancel)
}

/// The same for a cut. `room` is for somebody who waits: the kilobits per second that the pictures may take. Then every
/// size is tried only once, about where it would end up.
pub(super) fn learn(
    ffmpeg: &Ffmpeg,
    cut: &Cut,
    info: Info,
    room: Option<f64>,
    cancel: &Cancel,
) -> Result<Analysis> {
    let stamp = Stamp::of(&cut.path);
    let video = info
        .video
        .clone()
        .ok_or_else(|| MediaError::Unsupported("it has no pictures".into()))?;
    let (from, to) = (cut.from, cut.to);
    let look = Look::of(&video, 0, 60);
    let packets = packets::of(ffmpeg, &cut.path, &video, (from, to), cancel)?;
    let keys: Vec<f64> = packets.iter().filter(|it| it.key).map(|it| it.at).collect();
    let ways = video::ways(ffmpeg, Codec::H264, &video, &look, Scaling::Sharp);
    let card = ways[0].encoder.has_levels().then_some(ways[0].encoder);

    let thorough = room.is_none();
    let count = match thorough {
        true => 12,
        false => ((to - from) / 4.0) as usize,
    };
    let places = measure::quick_places(from, to, &keys, count.clamp(2, 12));
    let source = Source::Places(cut.path.clone(), places);
    let mut samples = Samples::new(ffmpeg, cancel, &video, source, look, card).guided_by(&packets);
    let halves = look.fps() >= 47.0;
    let trials = match room {
        Some(room) => {
            let rate = packets::usual_rate(&packets, to - from, &look);
            quick_trials(
                look.lines(),
                halves,
                pace::level_for(rate, room) - LEVEL_SHIFT,
            )
        }
        None => thorough_trials(look.lines(), halves),
    };
    let (mut read, seen) = try_all(&mut samples, &trials, if thorough { TOGETHER } else { 4 })?;
    if !thorough && !packets.is_empty() {
        let recording = packets::usual_rate(&packets, to - from, &look) * CARD_GAIN;
        correct(&mut read, look.lines(), |rate| {
            pace::agreed(rate, recording)
        });
    }
    let movement = samples.movement();
    let mut sizes = by_key(&packets, &keys, from);
    let mut exact = false;
    if let (true, Some(card)) = (thorough && to - from <= LONGEST, card) {
        let way = ways.iter().find(|way| way.encoder == card);
        let made = way.map(|way| {
            let mut args = way.decoder(&video);
            args.add("-an -sn -dn");
            args.input(&cut.path, from, Some(to - from));
            args.pair("-map", format!("0:{}", video.stream));
            args.pair("-vf", way.filters(&video, &look));
            let level = Control::Level(pace::USUAL);
            args.join(way.encoder(Effort::Balanced, level, look.fps()));
            args.add("-force_key_frames source -f framecrc pipe:1");
            run::output(ffmpeg, &args, cancel)
        });
        match made {
            Some(Ok(text)) => {
                let mut made = packets::read(&String::from_utf8_lossy(&text), 1).swap_remove(0);
                made.sort_by(|a, b| a.at.total_cmp(&b.at));
                made.iter_mut().for_each(|packet| packet.at += from);
                let sum: f64 = made.iter().map(|packet| packet.bytes).sum();
                if sum > 0.0 {
                    // The samples were off by this much at the largest size, so they are at all others.
                    let true_rate = sum * 0.008 / (to - from) * CARD_GAIN;
                    correct(&mut read, look.lines(), |_| true_rate);
                    sizes = by_key(&made, &keys, from);
                    exact = true;
                }
            }
            Some(Err(MediaError::Cancelled)) => return Err(MediaError::Cancelled),
            _ => {}
        }
    }
    Ok(Analysis {
        version: VERSION,
        stamp,
        info,
        from,
        to,
        lines: look.lines(),
        keys,
        sizes,
        exact,
        movement,
        seen,
        trials: read,
    })
}

/// The same for a file that is nothing but samples of a longer video. `info` is about that video.
pub(super) fn learn_samples(
    ffmpeg: &Ffmpeg,
    path: &Path,
    info: Info,
    cancel: &Cancel,
) -> Result<Analysis> {
    let stamp = Stamp::of(path);
    let video = info
        .video
        .clone()
        .ok_or_else(|| MediaError::Unsupported("it has no pictures".into()))?;
    let look = Look::of(&video, 0, 60);
    let source = Source::Ready(path.to_owned());
    let mut samples = Samples::new(ffmpeg, cancel, &video, source, look, card(ffmpeg));
    let trials = wide_trials(look.lines(), look.fps() >= 47.0);
    let (read, seen) = try_all(&mut samples, &trials, 4)?;
    let movement = samples.movement();
    Ok(Analysis {
        version: VERSION,
        stamp,
        from: 0.0,
        to: info.duration,
        info,
        lines: look.lines(),
        keys: Vec::new(),
        sizes: vec![(0.0, 1.0)],
        exact: false,
        movement,
        seen,
        trials: read,
    })
}

/// Runs `together` trials at once. `false` if nothing here can compare pictures.
#[allow(clippy::type_complexity)]
fn try_all(
    samples: &mut Samples,
    trials: &[Trial],
    together: usize,
) -> Result<(Vec<(Trial, Reading)>, bool)> {
    let mut read = Vec::new();
    let mut seen = true;
    for some in trials.chunks(together) {
        let readings = match samples.readings(some)? {
            Some(readings) => readings,
            None => {
                seen = false;
                let rates = samples.rates(some)?.into_iter();
                rates.map(|rate| Reading { rate, score: 0.0 }).collect()
            }
        };
        read.extend(some.iter().copied().zip(readings));
    }
    Ok((read, seen))
}

/// Moves all rates by what is known better about the largest size at the usual level.
fn correct(read: &mut [(Trial, Reading)], lines: u32, better: impl Fn(f64) -> f64) {
    let level = pace::USUAL - LEVEL_SHIFT;
    let near = read
        .iter()
        .filter(|(trial, _)| trial.lines == lines && !trial.half)
        .min_by(|a, b| {
            (a.0.level - level)
                .abs()
                .total_cmp(&(b.0.level - level).abs())
        });
    let Some((trial, reading)) = near else { return };
    let guessed = reading.rate * (pace::SLOPE * (trial.level - level)).exp();
    let factor = better(guessed) / guessed.max(0.1);
    for (_, reading) in read {
        reading.rate *= factor;
    }
}

/// The largest size and two smaller ones.
fn sizes(lines: u32) -> Vec<u32> {
    let even = |share: f64| ((f64::from(lines) * share / 2.0) as u32 * 2).max(2);
    let mut sizes = vec![lines, even(2.0 / 3.0), even(0.42)];
    sizes.dedup();
    sizes
}

/// Sizes and quantizers that say enough about all others.
fn thorough_trials(lines: u32, halves: bool) -> Vec<Trial> {
    let sizes = sizes(lines);
    let trial = |lines, half, level| Trial { lines, half, level };
    let mut all = Vec::new();
    for level in LEVELS {
        all.extend(sizes.iter().map(|&lines| trial(lines, false, level)));
    }
    if halves {
        all.extend([sizes[0], sizes[sizes.len() - 1]].map(|lines| trial(lines, true, 32.0)));
    }
    all
}

/// Two quantizers for each size, for somebody who asks about many sizes of a file one after the other.
fn wide_trials(lines: u32, halves: bool) -> Vec<Trial> {
    let sizes = sizes(lines);
    let trial = |lines, half, level| Trial { lines, half, level };
    let mut all: Vec<_> = sizes.iter().map(|&it| trial(it, false, 27.0)).collect();
    if halves {
        all.push(trial(sizes[sizes.len() / 2], true, 27.0));
    }
    all.extend(sizes.iter().map(|&it| trial(it, false, 38.0)));
    all
}

/// One trial for each size. `level` is what the largest one probably gets. Smaller ones need fewer bits and get finer
/// pictures from the same rate.
fn quick_trials(lines: u32, halves: bool, level: f64) -> Vec<Trial> {
    let trial = |size: u32, half| {
        let fewer = 2.0 * (f64::from(size) / f64::from(lines)).ln() + if half { -0.4 } else { 0.0 };
        let level = (level + fewer / pace::SLOPE).clamp(20.0, 42.0);
        Trial {
            lines: size,
            half,
            level,
        }
    };
    let sizes = sizes(lines);
    let mut all: Vec<_> = sizes.iter().map(|&size| trial(size, false)).collect();
    if halves {
        all.push(trial(sizes[sizes.len() / 2], true));
    }
    all
}

/// Joins the pictures from one key frame of the recording to the next, but not many short stretches.
fn by_key(packets: &[Packet], keys: &[f64], from: f64) -> Vec<(f64, f64)> {
    let mut sizes = vec![(from, 0.0)];
    let mut keys = keys.iter().copied().peekable();
    for packet in packets {
        while let Some(key) = keys.next_if(|key| *key <= packet.at + 0.002) {
            if key - sizes[sizes.len() - 1].0 > 0.45 {
                sizes.push((key, 0.0));
            }
        }
        if let Some(last) = sizes.last_mut() {
            last.1 += packet.bytes;
        }
    }
    sizes
}

/// What was learned since the program started, the latest last.
static KNOWN: Mutex<Vec<Arc<Analysis>>> = Mutex::new(Vec::new());
/// A window shows a few clips at once at most.
const KEPT: usize = 8;

/// Lets [`plan`](super::plan) and [`fit`](super::fit) use it for this clip from now on.
pub fn remember(analysis: Analysis) {
    keep(Arc::new(analysis));
}

pub(super) fn keep(analysis: Arc<Analysis>) {
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    known.retain(|old| {
        let same = old.stamp.fits(&analysis.stamp);
        // A better one that knows as much stays.
        !same || old.exact && !analysis.exact
    });
    known.push(analysis);
    if known.len() > KEPT {
        known.remove(0);
    }
}

/// The best that is known about this cut.
pub(super) fn known(cut: &Cut) -> Option<Arc<Analysis>> {
    let stamp = Stamp::of(&cut.path);
    let known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let fits = |it: &&Arc<Analysis>| it.stamp.fits(&stamp) && it.covers(cut);
    let all = known.iter().rev().filter(fits);
    all.max_by_key(|it| it.exact).cloned()
}

type Infos = Vec<(Stamp, Info)>;
static INFOS: Mutex<Infos> = Mutex::new(Vec::new());

/// The same as `probe`, but only once for each file.
pub(super) fn info(ffmpeg: &Ffmpeg, path: &Path) -> Result<Info> {
    let stamp = Stamp::of(path);
    let all = || INFOS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, info)) = all().iter().find(|(known, _)| *known == stamp) {
        return Ok(info.clone());
    }
    let info = probe(ffmpeg, path)?;
    let mut infos = all();
    if infos.len() >= 32 {
        infos.remove(0);
    }
    infos.push((stamp, info.clone()));
    Ok(info)
}

/// The encoder whose levels the samples may use.
pub(super) fn card(ffmpeg: &Ffmpeg) -> Option<Encoder> {
    encoders::working(ffmpeg, Codec::H264)
        .into_iter()
        .next()
        .filter(|encoder| encoder.has_levels())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::VideoInfo;

    /// Two calm seconds, two hard ones, and an encoder with the usual habits.
    fn analysis() -> Analysis {
        let reading = |trial: Trial| {
            let size = f64::from(trial.lines) / 1080.0;
            let half = if trial.half { 0.7 } else { 1.0 };
            let level = trial.level - 32.0;
            let reading = Reading {
                rate: 5000.0 * size.powf(1.5) * half * (-0.12 * level).exp(),
                score: search::score_of(1.5 - 0.13 * level + size),
            };
            (trial, reading)
        };
        let video = VideoInfo {
            codec: "h264".into(),
            pixel_format: "yuv420p".into(),
            width: 1920,
            height: 1080,
            fps: 60.0,
            rate: (60, 1),
            ..Default::default()
        };
        Analysis {
            version: VERSION,
            stamp: Stamp::default(),
            info: Info {
                duration: 4.0,
                bytes: 90_000_000,
                video: Some(video),
                ..Default::default()
            },
            from: 0.0,
            to: 4.0,
            lines: 1080,
            keys: vec![0.0, 1.0, 2.0, 3.0],
            sizes: vec![(0.0, 1e5), (1.0, 1e5), (2.0, 9e5), (3.0, 9e5)],
            exact: true,
            movement: 0.5,
            seen: true,
            trials: thorough_trials(1080, true)
                .into_iter()
                .map(reading)
                .collect(),
        }
    }

    fn cut(from: f64, to: f64) -> Cut {
        let whole = Cut::whole(Path::new("nowhere.mp4"), &analysis().info);
        Cut { from, to, ..whole }
    }

    #[test]
    fn what_was_not_tried_lies_between_what_was() {
        let analysis = analysis();
        let mut meter = analysis.meter(&cut(0.0, 4.0));
        let trial = |lines, half, level| Trial { lines, half, level };
        let mut read = |trial| meter.readings(&[trial]).unwrap().unwrap()[0];
        for (trial, rate, odds) in [
            (trial(1080, false, 32.0), 5000.0, 2.5),
            (trial(1080, false, 28.0), 5000.0 * 0.48f64.exp(), 3.02),
            // Beyond the last one it goes on in the same way.
            (trial(1080, false, 46.0), 5000.0 * (-1.68f64).exp(), 0.68),
            (trial(1080, true, 36.0), 3500.0 * (-0.48f64).exp(), 1.98),
            (trial(864, false, 32.0), 5000.0 * 0.8f64.powf(1.5), 2.3),
        ] {
            let found = read(trial);
            assert!(
                (found.rate / rate - 1.0).abs() < 0.02,
                "{trial:?}: {found:?}"
            );
            assert!(
                (search::odds(found.score) - odds).abs() < 0.05,
                "{trial:?}: {found:?}"
            );
        }
    }

    #[test]
    fn one_trial_for_each_size_is_near_what_it_gets() {
        let trials = quick_trials(1080, true, 36.0);
        let level = |lines, half| {
            let same = |trial: &&Trial| trial.lines == lines && trial.half == half;
            trials.iter().find(same).unwrap().level
        };
        assert_eq!((trials.len(), level(1080, false)), (4, 36.0));
        assert!((28.0..30.0).contains(&level(720, false)) && level(720, true) < level(720, false));
        // A blurred picture hardly gets better, a sharp one does.
        let mut analysis = analysis();
        analysis.trials = vec![(
            trials[1],
            Reading {
                rate: 2000.0,
                score: 75.0,
            },
        )];
        let finer = Trial {
            level: trials[1].level - 6.0,
            ..trials[1]
        };
        let found = analysis.meter(&cut(0.0, 4.0)).reading(&finer).score;
        assert!((82.0..86.0).contains(&found), "{found}");
    }

    #[test]
    fn a_calm_cut_needs_less() {
        let analysis = analysis();
        assert!((analysis.hardness(&cut(0.0, 2.0)) - 0.2).abs() < 1e-9);
        assert!((analysis.hardness(&cut(1.0, 3.0)) - 1.0).abs() < 1e-9);
        assert!((analysis.hardness(&cut(2.5, 4.0)) - 1.8).abs() < 1e-9);
        assert!(analysis.covers(&cut(1.0, 4.0)) && !analysis.covers(&cut(1.0, 4.5)));
    }

    #[test]
    fn stretches_only_start_at_key_frames_of_the_recording() {
        let packet = |at: i32| Packet {
            at: f64::from(at) / 10.0,
            bytes: 1.0,
            // The new encoding has one more.
            key: at % 7 == 0,
        };
        let packets: Vec<_> = (5..40).map(packet).collect();
        let sizes = by_key(&packets, &[1.0, 1.2, 2.0], 0.5);
        assert_eq!(sizes, [(0.5, 5.0), (1.0, 10.0), (2.0, 20.0)]);
    }

    #[test]
    fn it_survives_the_disk() {
        let clip = std::env::temp_dir().join(format!("snapclutch-known-{}", std::process::id()));
        std::fs::write(&clip, b"a clip").unwrap();
        let file = clip.with_extension("json");
        let mut analysis = analysis();
        analysis.stamp = Stamp::of(&clip);
        analysis.save(&file).unwrap();
        assert_eq!(Analysis::load(&file, &clip), Some(analysis));
        std::fs::write(&clip, b"another clip").unwrap();
        assert_eq!(Analysis::load(&file, &clip), None);
        std::fs::remove_file(clip).unwrap();
        std::fs::remove_file(file).unwrap();
    }
}
