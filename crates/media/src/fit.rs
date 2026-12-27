//! Makes a clip fit into a number of megabytes and look as good as it can.

mod budget;
mod make;
mod measure;
mod search;
mod split;
mod task;

use crate::probe::probe;
use crate::trim::{Cut, Done};
use crate::video::Look;
use crate::{Cancel, Ffmpeg, MediaError, Result};
use make::{make, Steps};
use measure::Source;
use search::Search;
use task::Task;

use serde::{Deserialize, Serialize};
use snapclutch_core::{Codec, Effort, ExportSettings};
use std::path::{Path, PathBuf};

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

/// Finds out how a cut would look in `target_mb`, without making it.
pub fn plan(
    ffmpeg: &Ffmpeg,
    cut: &Cut,
    target_mb: f32,
    settings: &ExportSettings,
    cancel: &Cancel,
) -> Result<FitPlan> {
    let info = probe(ffmpeg, &cut.path)?;
    let output = Output {
        target_mb: Some(target_mb),
        codec: settings.codec,
        effort: settings.effort,
        ..Default::default()
    };
    let task = Task::new(ffmpeg, cut, &info, &output, settings, cancel)?;
    let bytes = task.source_bytes();
    if task.may_copy(cut) && bytes <= task.limit as f64 {
        return Ok(FitPlan {
            fits: true,
            target_bytes: task.limit,
            minimum_bytes: bytes as u64,
            parts: 1,
            height: task.top.lines(),
            fps: task.top.fps().round() as u32,
            bitrate: task.source_rate() as u32,
            quality: 100.0,
        });
    }
    let mut samples = task.samples()?;
    let mut search = Search::new(&mut samples, task.range())?;
    let sound = task.sound_bytes(task.sound_rate());
    Ok(task.plan(&mut search, sound)?.1)
}

/// Writes a cut that is never larger than `output.target_mb`. `output.height` and `output.fps` are the most that
/// it may have. With `output.split` it becomes as many files as it needs, named `name 1.mp4`, `name 2.mp4` and
/// so on. Without it, [`MediaError::CannotFit`] comes back if it would look worse than `settings.floor`; a floor
/// of 0 makes it anyway.
pub fn fit(
    ffmpeg: &Ffmpeg,
    cut: &Cut,
    output: &Output,
    settings: &ExportSettings,
    to: &Path,
    cancel: &Cancel,
    progress: &mut dyn FnMut(f32),
) -> Result<Vec<Done>> {
    let info = probe(ffmpeg, &cut.path)?;
    let task = Task::new(ffmpeg, cut, &info, output, settings, cancel)?;
    if let Some(done) = task.copy(to)? {
        progress(1.0);
        return Ok(vec![done]);
    }
    progress(0.01);
    let mut samples = task.samples()?;
    // The sound is ready before the size is chosen, so what is left for the pictures is known exactly.
    let rate = task.sound_rate();
    let (found, sound) = std::thread::scope(|scope| {
        let sound = scope.spawn(|| task.sound(cut, rate, to));
        let found = Search::new(&mut samples, task.range());
        let sound = sound
            .join()
            .unwrap_or_else(|_| Err(MediaError::Other("the sound failed".into())));
        (found, sound)
    });
    let (mut search, sound) = (found?, sound?);
    progress(0.05);
    let sound_bytes = sound.bytes;
    let (choice, plan) = task.plan(&mut search, sound_bytes)?;
    if plan.fits {
        let mut steps = Steps::new(progress, 0.1, 1.0);
        let mut again = |factor: f64| task.choose(&mut search, sound_bytes, factor);
        let done = make(&task, cut, choice, sound, to, &mut steps, &mut again)?;
        return Ok(vec![done]);
    }
    if !output.split {
        return Err(MediaError::CannotFit(plan));
    }
    drop(sound);
    let parts = task.parts(&plan)?;
    // All parts get the same size, so that they belong together.
    let part = parts.iter().map(Cut::length).fold(0.0, f64::max);
    let sound = task.sound_bytes(task.sound_rate_for(part)) as f64 / cut.length() * part;
    let rate = budget::picture_rate(task.limit, part, task.top.fps(), sound as u64);
    let choice = search.best(rate * task.gain())?;
    let mut made = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        let share = |index: usize| 0.12 + 0.88 * index as f32 / parts.len() as f32;
        let mut steps = Steps::new(progress, share(index), share(index + 1));
        let to = numbered(to, index + 1);
        let sound = task.sound(part, task.sound_rate_for(part.length()), &to)?;
        // Parts that differ in size would look strange.
        let mut again = |_| Ok(choice);
        match make(&task, part, choice, sound, &to, &mut steps, &mut again) {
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
    let places = measure::places(0.0, duration, Some(&[]));
    (
        places.iter().map(|place| place.at).collect(),
        measure::LENGTH.min(duration),
    )
}

/// The same as [`plan`] for a video that does not exist yet, such as a project of the editor.
pub fn plan_samples(
    ffmpeg: &Ffmpeg,
    samples: &Samples,
    target_mb: f32,
    settings: &ExportSettings,
    cancel: &Cancel,
) -> Result<FitPlan> {
    let mut info = probe(ffmpeg, &samples.path)?;
    info.duration = samples.duration;
    info.sounds = Vec::new();
    if samples.sound {
        info.sounds.push(Default::default());
    }
    let cut = Cut::whole(&samples.path, &info);
    let output = Output {
        target_mb: Some(target_mb),
        codec: settings.codec,
        effort: settings.effort,
        ..Default::default()
    };
    let task = Task::new(ffmpeg, &cut, &info, &output, settings, cancel)?;
    let source = Source::Ready(samples.path.clone());
    let mut meter = task.meter(source)?;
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
    fn parts_get_numbers() {
        assert_eq!(
            numbered(Path::new("a/b.c.mp4"), 2),
            Path::new("a/b.c 2.mp4")
        );
    }
}
