//! Makes a clip fit into a number of megabytes and look as good as it can.

mod analysis;
mod budget;
mod index;
mod make;
mod measure;
mod pace;
mod packets;
mod parts;
mod search;
mod split;
mod task;

pub use analysis::{analyse, remember, Analysis};

use crate::probe::probe;
use crate::trim::{Cut, Done};
use crate::video::Look;
use crate::{Cancel, Ffmpeg, MediaError, Result};
use make::Steps;
use measure::{Source, Span, CARD_GAIN, LEVEL_SHIFT};
use pace::{SLOPE, USUAL};
use packets::Packet;
use parts::{Made, News, Order};
use search::{Choice, Reading, Search, Trial};
use task::Task;

use serde::{Deserialize, Serialize};
use snapclutch_core::{Codec, Effort, ExportSettings};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What a finished video should be. The same as `Output` in `ui/src/lib/api.ts`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Output {
    /// Megabytes to fit into, or `None` for a quality.
    pub target_mb: Option<f32>,
    /// 0 to 100.
    pub quality: f32,
    pub codec: Codec,
    /// 0 keeps what the source or canvas has.
    pub height: u32,
    pub fps: u32,
    pub effort: Effort,
    /// Split into parts that each fit, after the user agreed.
    pub split: bool,
    /// `None` puts it into the library.
    pub path: Option<PathBuf>,
    pub copy: bool,
}

impl Default for Output {
    fn default() -> Self {
        Self {
            target_mb: None,
            quality: 100.0,
            codec: Codec::H264,
            height: 0,
            fps: 0,
            effort: Effort::Balanced,
            split: false,
            path: None,
            copy: false,
        }
    }
}

/// What fitting a size would mean, before anything is made. The same as in `ui/src/lib/api.ts`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FitPlan {
    /// The quality is at least the floor of the settings.
    pub fits: bool,
    pub target_bytes: u64,
    /// Smallest size that is still watchable.
    pub minimum_bytes: u64,
    /// How many parts would be needed to stay watchable.
    pub parts: u32,
    pub height: u32,
    pub fps: u32,
    /// Of the pictures, in kilobits per second.
    pub bitrate: u32,
    /// 0 to 100, as predicted.
    pub quality: f32,
}

/// Finds out how a cut would look in `target_mb`, without making it. The first question about a cut takes one to
/// three seconds, unless [`remember`] got an [`Analysis`] of the clip before. All others take milliseconds.
pub fn plan(
    ffmpeg: &Ffmpeg,
    cut: &Cut,
    target_mb: f32,
    settings: &ExportSettings,
    cancel: &Cancel,
) -> Result<FitPlan> {
    if let Some(analysis) = analysis::known(cut) {
        return plan_with(ffmpeg, &analysis, cut, target_mb, settings);
    }
    let info = analysis::info(ffmpeg, &cut.path)?;
    let output = wanted(target_mb, settings);
    let task = Task::new(ffmpeg, cut, &info, &output, settings, cancel)?;
    if let Some(plan) = task.copied() {
        return Ok(plan);
    }
    let analysis = analysis::learn(ffmpeg, cut, info.clone(), Some(room(&task)), cancel)?;
    let plan = plan_with(ffmpeg, &analysis, cut, target_mb, settings);
    remember(analysis);
    plan
}

/// The same with an [`Analysis`] of the clip. It only counts, so it can follow a slider.
pub fn plan_with(
    ffmpeg: &Ffmpeg,
    analysis: &Analysis,
    cut: &Cut,
    target_mb: f32,
    settings: &ExportSettings,
) -> Result<FitPlan> {
    let output = wanted(target_mb, settings);
    let none = Cancel::default();
    let task = Task::new(ffmpeg, cut, &analysis.info, &output, settings, &none)?;
    if let Some(plan) = task.copied() {
        return Ok(plan);
    }
    let mut meter = analysis.meter(cut);
    let mut search = Search::new(&mut meter, task.range())?;
    let sound = task.sound_bytes(task.sound_rate());
    Ok(task.plan(&mut search, sound)?.1)
}

fn wanted(target_mb: f32, settings: &ExportSettings) -> Output {
    Output {
        target_mb: Some(target_mb),
        codec: settings.codec,
        effort: settings.effort,
        ..Default::default()
    }
}

/// Writes a cut that is never larger than `output.target_mb`. `output.height` and `output.fps` are the most that
/// it may have. With `output.split` it becomes as many files as it needs, named `name 1.mp4`, `name 2.mp4` and
/// so on. Without it, [`MediaError::CannotFit`] comes back if it would look worse than `settings.floor`; a floor
/// of 0 makes it anyway. It is quicker if [`remember`] got an [`Analysis`] of the clip, or if there was a [`plan`].
pub fn fit(
    ffmpeg: &Ffmpeg,
    cut: &Cut,
    output: &Output,
    settings: &ExportSettings,
    to: &Path,
    cancel: &Cancel,
    progress: &mut dyn FnMut(f32),
) -> Result<Vec<Done>> {
    // An early start can be in vain. Then the bar waits until the second one has caught up.
    let mut shown: f32 = 0.0;
    let progress = &mut |at: f32| {
        shown = shown.max(at.min(1.0));
        progress(shown);
    };
    let known = analysis::known(cut);
    let info = match &known {
        Some(known) => known.info.clone(),
        None => analysis::info(ffmpeg, &cut.path)?,
    };
    let task = Task::new(ffmpeg, cut, &info, output, settings, cancel)?;
    if let Some(done) = task.copy(to)? {
        progress(1.0);
        return Ok(vec![done]);
    }
    progress(0.01);
    let packets = match &known {
        Some(_) => Vec::new(),
        None => packets::of(ffmpeg, &cut.path, task.video, (cut.from, cut.to), cancel)?,
    };
    // Most clips keep their size and rate, so they can be started before all is known.
    if let (None, Some(start)) = (&known, hopeful(&task, &packets)) {
        if let Some(done) = start_early(&task, start, &packets, to, progress)? {
            return Ok(vec![done]);
        }
    }
    // It may have been compared with all others on the way.
    let known = match known.or_else(|| analysis::known(cut)) {
        Some(known) => known,
        None => {
            let room = Some(room(&task));
            let known = Arc::new(analysis::learn(ffmpeg, cut, info.clone(), room, cancel)?);
            analysis::keep(known.clone());
            known
        }
    };
    let sound = task.sound_bytes(task.sound_rate());
    let live = output.effort == Effort::Best && !known.exact;
    let (choice, plan) = match live {
        // Somebody with time gets the sizes that are close tried once more.
        true => {
            let places = measure::quick_places(cut.from, cut.to, known.keys(), 10);
            let mut samples = task
                .samples(Source::Places(cut.path.clone(), places))
                .guided_by(&packets);
            task.plan(&mut Search::new(&mut samples, task.range())?, sound)?
        }
        false => {
            let mut meter = known.meter(cut);
            task.plan(&mut Search::new(&mut meter, task.range())?, sound)?
        }
    };
    if plan.fits {
        let mut steps = Steps::new(progress, 0.05, 1.0);
        return Ok(vec![make_one(&task, &known, cut, choice, to, &mut steps)?]);
    }
    if !output.split {
        return Err(MediaError::CannotFit(plan));
    }
    let parts = task.parts(&plan)?;
    // All parts get the same size, so that they belong together.
    let part = parts.iter().map(Cut::length).fold(0.0, f64::max);
    let sound = task.sound_bytes(task.sound_rate_for(part)) as f64 / cut.length() * part;
    let rate = budget::picture_rate(task.limit, part, task.top.fps(), sound as u64);
    let mut meter = known.meter(cut);
    let choice = Search::new(&mut meter, task.range())?.best(rate * task.gain())?;
    let mut made: Vec<Done> = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        let share = |index: usize| 0.12 + 0.88 * index as f32 / parts.len() as f32;
        let mut steps = Steps::new(progress, share(index), share(index + 1));
        let to = numbered(to, index + 1);
        match make_one(&task, &known, part, choice, &to, &mut steps) {
            Ok(done) => made.push(done),
            Err(error) => {
                // Half of the parts are of no use to anybody.
                for done in made {
                    let _ = std::fs::remove_file(done.path);
                }
                return Err(error);
            }
        }
    }
    Ok(made)
}

/// Makes one file in the chosen format, or in a smaller one if nothing else is possible.
fn make_one(
    task: &Task,
    known: &Analysis,
    cut: &Cut,
    choice: Choice,
    to: &Path,
    steps: &mut Steps,
) -> Result<Done> {
    let way = task.ways_to(&task.look(&choice))[0];
    if way.encoder.has_levels() {
        match in_parts(task, known, cut, choice, to, steps) {
            Ok(Some(done)) => return Ok(done),
            // Then the next encoder has to do it.
            Ok(None) | Err(MediaError::Other(_) | MediaError::Unsupported(_)) => {}
            Err(error) => return Err(error),
        }
    }
    let sound = task.sound(cut, task.sound_rate_for(cut.length()), to, task.cancel)?;
    make::make(task, cut, choice, sound, to, steps)
}

fn in_parts(
    task: &Task,
    known: &Analysis,
    cut: &Cut,
    mut choice: Choice,
    to: &Path,
    steps: &mut Steps,
) -> Result<Option<Done>> {
    let fps = task.video.fps;
    let parts = packets::parts(known.keys(), cut.from, cut.to, fps);
    let mut shares: Vec<f64> = parts
        .iter()
        .map(|part| {
            known
                .bytes(part.at, part.at + part.end - part.start)
                .max(1.0)
        })
        .collect();
    if !known.exact {
        shares = packets::calmer(&shares, &parts);
    }
    let mut meter = known.meter(cut);
    let search = Search::new(&mut meter, task.range())?;
    for _ in 0..4 {
        let look = task.look(&choice);
        let usual = Trial {
            lines: look.lines(),
            half: choice.half,
            level: USUAL - LEVEL_SHIFT,
        };
        let order = Order {
            cut,
            way: task.ways_to(&look)[0],
            look,
            guesses: divided(search.rate(&usual) / CARD_GAIN, cut.length(), &shares),
            parts: &parts,
        };
        match parts::make::<()>(task, &order, None, to, &mut |at| steps.at(at))? {
            Made::Done(mut done, level) => {
                steps.finish();
                done.quality = Some(quality_at(&choice, level) as f32);
                return Ok(Some(done));
            }
            // Even its coarsest pictures take too much room. This happens with noise.
            Made::TooLarge | Made::Stopped => {
                choice = Choice {
                    lines: (look.lines() * 3 / 5).max(2),
                    half: task.range().halves,
                    level: choice.level - 5.0,
                    quality: choice.quality * 0.7,
                }
            }
        }
    }
    Ok(None)
}

/// Spreads the bytes of a rate in kilobits per second.
fn divided(rate: f64, length: f64, shares: &[f64]) -> Vec<f64> {
    let all: f64 = shares.iter().sum();
    let bytes = rate * 125.0 * length;
    shares
        .iter()
        .map(|share| bytes * share / all.max(1e-6))
        .collect()
}

/// What the choice looks like if the card ended at another level.
fn quality_at(choice: &Choice, level: f64) -> f64 {
    let wrong = level - LEVEL_SHIFT - choice.level;
    search::moved(choice.quality, (-SLOPE * wrong).exp())
}

/// Up to this level the largest format is the best one. It lost at most two points on 12 of 13 recordings.
const SURE: f64 = 38.0;
/// Up to this one it often is, so it is made while all sizes are compared.
const HOPEFUL: f64 = 46.0;
/// The guess of the level may be this wrong before anything was tried.
const VAGUE: f64 = 1.5;
/// A smaller format has to look better by this much to be worth starting again.
const WORTH: f64 = 1.5;

/// The level for the largest format, guessed without looking at a single picture.
struct Start {
    way: crate::video::Way,
    level: f64,
    /// Kilobits per second at the usual level.
    rate: f64,
}

/// What is found out while the first parts are made.
enum Found {
    /// How the largest format looks, if hardly anything can be better.
    Glance(Reading, Vec<Span>),
    All(Arc<Analysis>),
}

/// Whether the clip may keep its size and rate.
fn hopeful(task: &Task, packets: &[Packet]) -> Option<Start> {
    let way = *task.ways_to(&task.top).first()?;
    if !way.encoder.has_levels() || task.output.effort == Effort::Best || packets.is_empty() {
        return None;
    }
    let rate = packets::usual_rate(packets, task.cut.length(), &task.top);
    let level = pace::level_for(rate, room(task));
    (level <= HOPEFUL).then_some(Start { way, level, rate })
}

/// Kilobits per second that the pictures may take.
fn room(task: &Task) -> f64 {
    task.room(task.sound_bytes(task.sound_rate()))
        .min(task.ceiling())
}

/// Encodes in the largest format while samples show whether that is right. `None` if it is not.
fn start_early(
    task: &Task,
    start: Start,
    packets: &[Packet],
    to: &Path,
    progress: &mut dyn FnMut(f32),
) -> Result<Option<Done>> {
    let (cut, fps) = (task.cut, task.video.fps);
    let keys: Vec<f64> = packets.iter().filter(|it| it.key).map(|it| it.at).collect();
    let sizes: Vec<_> = packets
        .iter()
        .map(|packet| (packet.at, packet.bytes))
        .collect();
    let parts = packets::parts(&keys, cut.from, cut.to, fps);
    let shares = packets::calmer(&packets::shares(&sizes, &parts, fps), &parts);
    let trial = Trial {
        lines: task.top.lines(),
        half: false,
        level: start.level.clamp(pace::CLEAN, SURE) - LEVEL_SHIFT,
    };
    let count = match task.output.effort {
        Effort::Fast => 5,
        _ => 8,
    };
    let places = measure::quick_places(
        cut.from,
        cut.to,
        &keys,
        ((cut.length() / 3.0) as usize).clamp(2, count),
    );
    let room = room(task);
    let find = |stop: &Cancel| {
        if start.level > SURE - VAGUE {
            let info = task.info.clone();
            let known = analysis::learn(task.ffmpeg, cut, info, Some(room), stop)?;
            return Ok(Found::All(Arc::new(known)));
        }
        let source = Source::Places(cut.path.clone(), places.clone());
        let card = analysis::card(task.ffmpeg);
        let samples = measure::Samples::new(task.ffmpeg, stop, task.video, source, task.top, card);
        let (reading, spans) = samples.guided_by(packets).glance(trial)?;
        Ok(Found::Glance(reading, spans))
    };
    let mut quality = None;
    let mut judge = |found: Found| match found {
        Found::Glance(reading, spans) => {
            let rate =
                reading.rate / CARD_GAIN * (SLOPE * (trial.level + LEVEL_SHIFT - USUAL)).exp();
            let rate = pace::agreed(rate, start.rate);
            let choice = Choice {
                lines: trial.lines,
                half: false,
                quality: reading.score,
                level: trial.level,
            };
            let level = pace::level_for(rate, room);
            // Close to what the user accepts, all sizes have to be compared.
            if level > SURE + VAGUE || quality_at(&choice, level) < task.floor + 8.0 {
                return None;
            }
            quality = Some(choice);
            let guesses = divided(rate, cut.length(), &shares);
            Some(refined(&guesses, &parts, &spans))
        }
        Found::All(known) => {
            analysis::keep(known.clone());
            let (choice, rate) = stays(task, &known)?;
            quality = Some(choice);
            Some(divided(rate, cut.length(), &shares))
        }
    };
    let order = Order {
        cut,
        way: start.way,
        look: task.top,
        guesses: divided(start.rate, cut.length(), &shares),
        parts: &parts,
    };
    let news = News {
        find: &find,
        judge: &mut judge,
        // Without knowing more, only a clip that surely keeps its size may go on.
        needed: start.level > SURE,
    };
    let mut report = |at: f64| progress(0.02 + 0.96 * at as f32);
    match parts::make(task, &order, Some(news), to, &mut report) {
        Ok(Made::Done(mut done, level)) => {
            progress(1.0);
            done.quality = quality
                .map(|choice| quality_at(&choice, level) as f32)
                .filter(|quality| quality.is_finite());
            Ok(Some(done))
        }
        Ok(Made::Stopped | Made::TooLarge) => Ok(None),
        Err(MediaError::Other(_) | MediaError::Unsupported(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

/// The largest format, if nothing looks much better, and its kilobits per second at the usual level.
fn stays(task: &Task, known: &Analysis) -> Option<(Choice, f64)> {
    let mut meter = known.meter(task.cut);
    let mut search = Search::new(&mut meter, task.range()).ok()?;
    let sound = task.sound_bytes(task.sound_rate());
    let (best, plan) = task.plan(&mut search, sound).ok()?;
    let largest = search.largest(task.room(sound) * task.gain()).ok()?;
    if !plan.fits || largest.quality < best.quality - WORTH || largest.quality < task.floor {
        return None;
    }
    let usual = Trial {
        lines: largest.lines,
        half: false,
        level: USUAL - LEVEL_SHIFT,
    };
    Some((largest, search.rate(&usual) / CARD_GAIN))
}

/// Corrects the guess of each part by the samples that lie in it. One sample says only half of the truth.
fn refined(guesses: &[f64], parts: &[packets::Part], spans: &[Span]) -> Vec<f64> {
    if spans.is_empty() {
        return guesses.to_vec();
    }
    let mean = spans.iter().map(|span| span.share.ln()).sum::<f64>() / spans.len() as f64;
    let mut new: Vec<f64> = guesses
        .iter()
        .zip(parts)
        .map(|(guess, part)| {
            let range = part.at - 0.01..part.at + (part.end - part.start) - 0.01;
            let own: Vec<f64> = spans
                .iter()
                .filter(|span| range.contains(&span.at))
                .map(|span| span.share.ln() - mean)
                .collect();
            let count = own.len() as f64;
            guess * (own.iter().sum::<f64>() / (count + 1.0)).exp()
        })
        .collect();
    let factor = guesses.iter().sum::<f64>() / new.iter().sum::<f64>().max(1e-6);
    new.iter_mut().for_each(|guess| *guess *= factor);
    new
}

/// `clip.mp4` becomes `clip 2.mp4`.
fn numbered(path: &Path, number: usize) -> PathBuf {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!("{name} {number}.mp4"))
}

/// How good a finished file looks next to the cut it was made from, 0 to 100. It takes a second or two, so do it
/// after the user has the file.
pub fn quality(ffmpeg: &Ffmpeg, cut: &Cut, file: &Path, cancel: &Cancel) -> Result<f32> {
    let source = probe(ffmpeg, &cut.path)?;
    let result = probe(ffmpeg, file)?;
    let (Some(source), Some(result)) = (&source.video, &result.video) else {
        return Err(MediaError::Unsupported("it has no pictures".into()));
    };
    let half = result.fps < source.fps * 0.6;
    let look = Look {
        rate: match half {
            true => (result.rate.0 * 2, result.rate.1),
            false => result.rate,
        },
        ..Look::of(source, 0, 0)
    };
    measure::quality(ffmpeg, cancel, (cut, source), (file, result), look, half).map(|it| it as f32)
}

/// A few short stretches of a longer video, in one file, one after the other.
#[derive(Clone, Debug, PartialEq)]
pub struct Samples {
    pub path: PathBuf,
    /// Seconds of the whole video that they stand for.
    pub duration: f64,
    /// It will have sound.
    pub sound: bool,
}

/// Where to take samples from a video of this length, in seconds, and how long each one has to be. The editor
/// renders these with [`Rate::Intermediate`](crate::Rate) for [`plan_samples`].
pub fn sample_places(duration: f64) -> (Vec<f64>, f64) {
    let places = measure::places(0.0, duration, Some(&[]), measure::count(duration));
    (
        places.iter().map(|place| place.at).collect(),
        measure::LENGTH.min(duration),
    )
}

/// The same as [`plan`] for a video that does not exist yet, such as a project of the editor. Only the first question
/// about a file takes long.
pub fn plan_samples(
    ffmpeg: &Ffmpeg,
    samples: &Samples,
    target_mb: f32,
    settings: &ExportSettings,
    cancel: &Cancel,
) -> Result<FitPlan> {
    let mut info = analysis::info(ffmpeg, &samples.path)?;
    info.duration = samples.duration;
    info.sounds = Vec::new();
    if samples.sound {
        info.sounds.push(Default::default());
    }
    let cut = Cut::whole(&samples.path, &info);
    let known = match analysis::known(&cut) {
        Some(known) => known,
        None => {
            let known = analysis::learn_samples(ffmpeg, &samples.path, info.clone(), cancel)?;
            let known = Arc::new(known);
            analysis::keep(known.clone());
            known
        }
    };
    let output = wanted(target_mb, settings);
    let task = Task::new(ffmpeg, &cut, &info, &output, settings, cancel)?;
    let mut meter = known.meter(&cut);
    let mut search = Search::new(&mut meter, task.range())?;
    let sound = task.sound_bytes(task.sound_rate());
    Ok(task.plan(&mut search, sound)?.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_speaks_the_language_of_the_window() {
        let text = r#"{"targetMb":10,"quality":80,"codec":"h264","height":0,"fps":0,"effort":"best","split":true,"path":null,"copy":true}"#;
        let output: Output = serde_json::from_str(text).unwrap();
        assert_eq!(output.target_mb, Some(10.0));
        assert_eq!(output.effort, Effort::Best);
        assert!(output.split);
        let plan = serde_json::to_value(FitPlan::default()).unwrap();
        for name in [
            "fits",
            "targetBytes",
            "minimumBytes",
            "parts",
            "height",
            "fps",
            "bitrate",
            "quality",
        ] {
            assert!(plan.get(name).is_some(), "{name}");
        }
    }

    #[test]
    fn samples_correct_the_parts_they_lie_in() {
        let parts = packets::parts(&[0.0, 4.0, 8.0], 0.0, 12.0, 60.0);
        let span = |at, share| Span { at, share };
        let new = refined(&[100.0; 3], &parts, &[span(0.0, 0.1), span(4.0, 0.4)]);
        assert!(new[0] < 70.0 && new[1] > 130.0 && (new.iter().sum::<f64>() - 300.0).abs() < 1e-6);
        assert_eq!(refined(&[1.0, 2.0, 3.0], &parts, &[]), [1.0, 2.0, 3.0]);
    }

    #[test]
    fn parts_get_numbers() {
        assert_eq!(
            numbered(Path::new("a/b.c.mp4"), 2),
            Path::new("a/b.c 2.mp4")
        );
    }
}
