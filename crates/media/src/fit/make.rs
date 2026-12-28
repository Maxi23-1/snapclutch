//! Encodes until the size is right.

use super::budget::{self, Next};
use super::search::Choice;
use super::task::{Task, Track};
use crate::encoders::{Control, Encoder};
use crate::frames;
use crate::run::{beside, Args, Progress, Unfinished};
use crate::trim::{Cut, Done};
use crate::video::{self, Look, Route, Way};
use crate::{MediaError, Result};
use std::path::{Path, PathBuf};

/// How the logarithm of the size of a file from NVENC shrinks with every level. It hardly depends on the clip.
const LEVEL_SLOPE: f64 = 0.135;
/// What NVENC calls the level at which it needs as many bits as the cheap encoder, on average.
const LEVEL_SHIFT: f64 = 5.0;
/// Pictures from NVENC at this level look like the source.
const LEVEL_CLEAN: f64 = 24.0;
/// Share of the room that the encoder is asked to fill. Most give a little more than they were asked for.
const AIM: f64 = 0.965;
/// The samples were not like the clip if the size is wrong by more than this. Then another size may be better.
const SURPRISE: f64 = 1.35;
/// How far a surprise may change the choice. A factor belongs to one level, and far from there it is wrong.
const DOUBTFUL: f64 = 2.5;
/// Tries before the pictures get smaller, because no encoder can make every clip as small as one likes.
const TRIES: usize = 3;

/// Encodes the pictures until their size is right, and joins them with the sound. `again` chooses once more when
/// the clip turns out to need so many times the bits that the samples promised.
pub fn make(
    task: &Task,
    cut: &Cut,
    choice: Choice,
    mut sound: Track,
    to: &Path,
    steps: &mut Steps,
    again: &mut dyn FnMut(f64) -> Result<Choice>,
) -> Result<Done> {
    let length = cut.length();
    let tables = budget::container(length, task.look(&choice).fps(), sound.bytes > 0);
    let room = task.limit.saturating_sub(sound.bytes + tables).max(1);
    let most = room as f64 * AIM / 125.0 / length;
    let first = most.min(task.ceiling());
    let mut pass = Pass::new(task, cut, choice, most, to);
    let mut rate = first;
    let mut spare: Option<(Unfinished, Way)> = None;
    let mut known = Vec::new();

    for total in 1..=3 * TRIES as u32 {
        steps.start(total);

        let pictures = Unfinished::next_to(to)?;
        let (way, mut got) = pass.encode(rate, &pictures.path, steps)?;
        let factor = got as f64 / (rate * 125.0 * length);
        let surprised = !(1.0 / SURPRISE..=SURPRISE).contains(&factor);
        if total == 1 && way.encoder.has_levels() && surprised {
            let believed = factor.clamp(1.0 / DOUBTFUL, DOUBTFUL);
            let better = again(believed)?;
            let other = (better.lines, better.half) != (pass.choice.lines, pass.choice.half);
            pass.choice.quality = better.quality;
            if other {
                pass = Pass::new(task, cut, better, most, to);
                pass.level.1 += (factor / believed).ln() / LEVEL_SLOPE;
                rate = first;
                continue;
            }
        }
        // If there are more bits than the clip needs, using them up is no goal.
        let clean = match way.encoder.has_levels() {
            true => pass.level(rate) <= LEVEL_CLEAN,
            false => pass.choice.quality > 95.0,
        };
        let easy = rate >= task.ceiling() || clean;
        if got <= room + sound.bytes / 4 {
            let mut file = join(task, &pictures, &sound, to)?;
            let mut bytes = size(&file)?;
            let over = bytes.saturating_sub(task.limit);
            if over > 0 && over * 4 < sound.bytes && sound.rate >= 96 {
                // Taking it from the sound is much quicker than encoding all pictures again.
                let share = 1.0 - 1.2 * over as f64 / sound.bytes as f64;
                let smaller = (f64::from(sound.rate) * share) as u32;
                sound = task.sound(cut, smaller, to)?;
                file = join(task, &pictures, &sound, to)?;
                bytes = size(&file)?;
            }
            if bytes <= task.limit {
                // The tables may be smaller than expected, and then there was more room.
                got = got.min(room);
                let old = spare.as_ref().map_or(Ok(0), |(old, _)| size(old))?;
                if old < bytes {
                    spare = Some((file, way));
                }
            } else {
                got = got.max(room) + bytes - task.limit;
            }
        }
        known.push((rate, got));
        let tries = known.len();
        let next = budget::correct(&known, room);
        let empty = spare
            .as_ref()
            .is_some_and(|(file, _)| size(file).is_ok_and(|bytes| bytes < task.limit / 5 * 4));
        let enough = tries >= if empty { TRIES + 1 } else { TRIES };
        match (next, spare.take()) {
            (Next::Again(better), old) if !easy && !enough || old.is_none() => {
                rate = better;
                spare = old;
            }
            (_, Some((file, way))) => {
                steps.finish();
                return Ok(Done {
                    bytes: file.finish()?,
                    path: to.to_owned(),
                    duration: length,
                    width: pass.look.width,
                    height: pass.look.height,
                    fps: pass.look.fps(),
                    codec: way.encoder.codec,
                    encoder: Some(way.encoder.kind),
                    quality: Some(pass.choice.quality as f32),
                });
            }
            (_, None) => rate *= AIM,
        }
        if tries == TRIES && spare.is_none() {
            // Even its coarsest pictures take too much room. This happens with noise.
            let smaller = Choice {
                lines: (pass.look.lines() * 3 / 5).max(2),
                half: task.range().halves,
                level: pass.choice.level - 5.0,
                quality: pass.choice.quality * 0.7,
            };
            pass = Pass::new(task, cut, smaller, most, to);
            rate = first;
            known.clear();
        }
    }
    Err(MediaError::Other("no encoder reaches this size".into()))
}

fn join(task: &Task, pictures: &Unfinished, sound: &Track, to: &Path) -> Result<Unfinished> {
    let file = Unfinished::next_to(to)?;
    let sound = sound.file.as_ref().map(|file| file.path.as_path());
    frames::join(task.ffmpeg, &pictures.path, sound, &file.path, task.cancel)?;
    Ok(file)
}

fn size(file: &Unfinished) -> Result<u64> {
    Ok(std::fs::metadata(&file.path)?.len())
}

/// Encodes the same pictures with different rates.
struct Pass<'a> {
    task: &'a Task<'a>,
    cut: &'a Cut,
    choice: Choice,
    look: Look,
    ways: Vec<Way>,
    /// Where x264 keeps what it learned in its first pass.
    log: PathBuf,
    /// The first pass is done.
    counted: bool,
    /// For encoders with levels: a rate, and the level that should give it.
    level: (f64, f64),
}

impl<'a> Pass<'a> {
    fn new(task: &'a Task<'a>, cut: &'a Cut, choice: Choice, rate: f64, to: &Path) -> Self {
        let look = task.look(&choice);
        let scaled = (look.width, look.height) != (task.video.width, task.video.height);
        // The scalers of the cards are not good enough, see `video.rs`.
        let ways = task.ways.iter().copied();
        let ways = ways
            .filter(|way| !scaled || way.route == Route::Memory)
            .collect();
        Self {
            task,
            cut,
            choice,
            look,
            ways,
            log: beside(to, "log"),
            counted: false,
            level: (
                rate,
                choice.level + LEVEL_SHIFT + task.gain().ln() / LEVEL_SLOPE,
            ),
        }
    }

    /// The level that should give this rate.
    fn level(&self, rate: f64) -> f64 {
        let (known, level) = self.level;
        level - (rate / known).ln() / LEVEL_SLOPE
    }

    /// Gives the size of the file.
    fn encode(&mut self, rate: f64, to: &Path, steps: &mut Steps) -> Result<(Way, u64)> {
        if self.ways[0].encoder != Encoder::X264 {
            let way = self.run(&|_| Args::new(), rate, to, (0.0, 1.0), steps)?;
            return Ok((way, std::fs::metadata(to)?.len()));
        }
        let log = self.log.clone();
        let pass = |number: &str| {
            let mut args = Args::new();
            args.pair("-pass", number).add("-passlogfile").path(&log);
            args
        };
        let mut start = 0.0;
        if !self.counted {
            start = 0.4;
            // The file of the first pass is overwritten by the second.
            self.run(&|_| pass("1"), rate, to, (0.0, start), steps)?;
            self.counted = true;
        }
        let way = self.run(&|_| pass("2"), rate, to, (start, 1.0), steps)?;
        Ok((way, std::fs::metadata(to)?.len()))
    }

    fn run(
        &self,
        extra: &dyn Fn(Way) -> Args,
        rate: f64,
        to: &Path,
        (start, end): (f64, f64),
        steps: &mut Steps,
    ) -> Result<Way> {
        let task = self.task;
        let length = self.cut.length();
        let arguments = |way: Way| {
            let mut args = way.decoder(task.video);
            args.add("-an -sn -dn");
            args.input(&self.cut.path, self.cut.from, Some(length));
            args.pair("-map", format!("0:{}", task.video.stream));
            args.pair("-vf", way.filters(task.video, &self.look));
            let control = match way.encoder.has_levels() {
                true => Control::Level(self.level(rate)),
                false => Control::Size(rate),
            };
            args.join(way.encoder(task.output.effort, control, self.look.fps()));
            args.join(extra(way)).add("-f mp4").path(to);
            args
        };
        let mut report = |at: Progress| {
            steps.at(start + at.at / length * (end - start));
            Ok(())
        };
        video::encode(
            task.ffmpeg,
            &self.ways,
            task.video,
            task.cancel,
            &arguments,
            &mut report,
        )
    }
}

impl Drop for Pass<'_> {
    fn drop(&mut self) {
        for end in ["-0.log", "-0.log.mbtree"] {
            let mut name = self.log.clone().into_os_string();
            name.push(end);
            let _ = std::fs::remove_file(name);
        }
    }
}

/// Turns the progress of single steps into one that never goes back.
pub struct Steps<'a> {
    report: &'a mut dyn FnMut(f32),
    from: f32,
    to: f32,
    now: (f32, f32),
}

impl<'a> Steps<'a> {
    pub fn new(report: &'a mut dyn FnMut(f32), from: f32, to: f32) -> Self {
        Self {
            report,
            from,
            to,
            now: (from, to),
        }
    }

    /// Nobody knows how many tries it takes, so each one gets most of what is left.
    pub fn start(&mut self, tries: u32) {
        let left = |tries: u32| 0.2f32.powi(tries as i32);
        let width = self.to - self.from;
        self.now = (
            self.to - width * left(tries - 1),
            self.to - width * left(tries),
        );
    }

    pub fn at(&mut self, share: f64) {
        let share = share.clamp(0.0, 1.0) as f32;
        (self.report)(self.now.0 + (self.now.1 - self.now.0) * share);
    }

    pub fn finish(&mut self) {
        (self.report)(self.to);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_never_goes_back() {
        let mut seen = Vec::new();
        let mut report = |at| seen.push(at);
        let mut steps = Steps::new(&mut report, 0.1, 1.0);
        for tries in 1..4 {
            steps.start(tries);
            for at in [0.0, 0.5, 1.0] {
                steps.at(at);
            }
        }
        steps.finish();
        assert!(seen.windows(2).all(|pair| pair[1] >= pair[0] - 1e-6));
        assert!((seen[0] - 0.1).abs() < 1e-6 && seen[9] == 1.0);
    }
}
