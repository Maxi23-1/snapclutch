//! Decides how a clip should be made. Nothing in here runs a program, so all of it can be tested with a model
//! of an encoder.
//!
//! Every clip has a height and a frame rate at which a given number of bits looks best. Too large, and every
//! block falls apart; too small, and it is a blur. Where that point is depends on the clip. So short samples are
//! tried at a few sizes, to learn how many bits each one needs and how it looks. What lies between them follows
//! from what is usual for games. If the answer matters more than the time, the sizes that are close are tried
//! too, with the bits that there will be.

use crate::Result;
use serde::{Deserialize, Serialize};

/// Heights that are tried, counted on the shorter side.
const LADDER: [u32; 11] = [2160, 1440, 1080, 900, 720, 600, 540, 480, 432, 360, 288];
/// Quantizer of the first trials. Clips that need fitting usually end up near this.
pub const FIRST: f64 = 32.0;
/// How the logarithm of the rate shrinks with every step of the quantizer. It hardly depends on the clip.
pub const STEP: f64 = super::pace::SLOPE;
/// Quantizers that make sense. Real encoders end at 51.
const FINEST: f64 = 16.0;
const COARSEST: f64 = 48.0;
/// Below this quantizer there is nothing to win by making a clip smaller.
const PLENTY: f64 = 23.0;
/// Halving the frame rate of a clip with a lot of movement costs this share of the quality. Studies of frame
/// rates (the Q-STAR model, LIVE-YT-HFR) find 5 to 15% for going from 60 to 30, and nothing for still pictures.
const JERK: f64 = 0.15;
/// Differences below this cannot be seen, so the larger picture wins.
const SAME: f64 = 0.8;

/// One short encoding of the samples.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trial {
    /// The shorter side.
    pub lines: u32,
    /// Only every second picture.
    pub half: bool,
    /// Quantizer of the cheap encoder. Higher is smaller and worse.
    pub level: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    /// Kilobits per second.
    pub rate: f64,
    /// 0 to 100, for the pictures alone.
    pub score: f64,
}

/// Something that can try an encoding.
pub trait Meter {
    /// Only how large they get, which is quick.
    fn rates(&mut self, trials: &[Trial]) -> Result<Vec<f64>>;
    /// Also how they look. `None` if nothing here can compare pictures.
    fn readings(&mut self, trials: &[Trial]) -> Result<Option<Vec<Reading>>>;
    /// How much one picture differs from the next, 0 to 1. Asked after the first trials.
    fn movement(&self) -> f64;
    /// Trials cost nothing.
    fn is_free(&self) -> bool {
        false
    }
}

/// What there is to choose from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    /// Largest shorter side.
    pub lines: u32,
    /// How often it may look at samples to find the best size.
    pub rounds: u32,
    /// Lines of the screen that people watch it on.
    pub view: u32,
    /// The frame rate can be halved.
    pub halves: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Choice {
    pub lines: u32,
    pub half: bool,
    /// 0 to 100, with the frame rate taken into account.
    pub quality: f64,
    /// Quantizer at which the cheap encoder would need the rate that was asked for.
    pub level: f64,
}

/// What the first trials say about one size.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Known {
    /// Logarithm of the lines.
    lines: f64,
    /// Logarithm of the rate at the first quantizer.
    rate: f64,
    /// How much better it looks than most games do, on the scale of the S-curve.
    bonus: f64,
}

pub struct Search<'a> {
    meter: &'a mut dyn Meter,
    range: Range,
    /// Smallest first.
    known: Vec<Known>,
    /// The same for half of the pictures: how the logarithm of the rate and the bonus change.
    half: (f64, f64),
    ladder: Vec<u32>,
}

/// Two sizes that are tried besides the largest. Large pictures cost the most time.
fn sounding(lines: u32) -> (u32, u32) {
    let high = lines.min(540);
    (high, (high * 5 / 8 / 2 * 2).max(2))
}

impl<'a> Search<'a> {
    pub fn new(meter: &'a mut dyn Meter, range: Range) -> Result<Self> {
        let (high, low) = sounding(range.lines);
        let trial = |lines, half| Trial {
            lines,
            half,
            level: FIRST,
        };
        let mut trials = vec![trial(low, false), trial(high, false)];
        if range.lines > high {
            trials.push(trial(range.lines, false));
        }
        let whole = trials.len();
        if range.halves {
            trials.push(trial(high, true));
        }
        let read = match meter.readings(&trials)? {
            Some(readings) => readings
                .iter()
                .zip(&trials)
                .map(|(reading, trial)| {
                    let usual = usual(trial.level, trial.lines, range.view);
                    (reading.rate, odds(reading.score) - odds(usual))
                })
                .collect(),
            None => meter
                .rates(&trials)?
                .into_iter()
                .map(|rate| (rate, 0.0))
                .collect::<Vec<_>>(),
        };
        let mut known: Vec<Known> = Vec::new();
        for (trial, &(rate, bonus)) in trials.iter().zip(&read).take(whole) {
            let lines = f64::from(trial.lines).ln();
            // Nothing at all happens in some clips. Then their rate is only the header of each picture.
            let mut rate = rate.max(0.1).ln();
            if let Some(last) = known.last() {
                let growth = (rate - last.rate) / (lines - last.lines).max(1e-6);
                rate = last.rate + growth.clamp(0.2, 3.0) * (lines - last.lines);
            }
            known.push(Known { lines, rate, bonus });
        }
        let half = match read.get(whole) {
            Some(&(rate, bonus)) => (
                (rate.max(0.1).ln() - known[1].rate).clamp(0.5f64.ln(), 0.0),
                bonus - known[1].bonus,
            ),
            None => (0.0, 0.0),
        };
        let mut ladder = vec![range.lines];
        ladder.extend(
            LADDER
                .iter()
                .filter(|&&lines| lines * 20 < range.lines * 19),
        );
        Ok(Self {
            meter,
            range,
            known,
            half,
            ladder,
        })
    }

    pub fn is_free(&self) -> bool {
        self.meter.is_free()
    }

    /// Logarithm of the rate at the first quantizer, and the bonus.
    fn at(&self, lines: u32, half: bool) -> (f64, f64) {
        let place = f64::from(lines).ln();
        let next = self
            .known
            .iter()
            .position(|known| known.lines >= place)
            .unwrap_or(self.known.len() - 1)
            .max(1);
        let (a, b) = (self.known[next - 1], self.known[next]);
        let share = (place - a.lines) / (b.lines - a.lines).max(1e-6);
        let rate = a.rate + (b.rate - a.rate) * share;
        let bonus = a.bonus + (b.bonus - a.bonus) * share.clamp(0.0, 1.0);
        match half {
            true => (rate + self.half.0, bonus + self.half.1),
            false => (rate, bonus),
        }
    }

    /// Kilobits per second that this takes.
    pub fn rate(&self, trial: &Trial) -> f64 {
        (self.at(trial.lines, trial.half).0 - STEP * (trial.level - FIRST)).exp()
    }

    /// The quantizer that gives this rate.
    fn level(&self, lines: u32, half: bool, rate: f64) -> f64 {
        FIRST + (self.at(lines, half).0 - rate.max(1.0).ln()) / STEP
    }

    /// The same as [`Self::best`] without trying anything more. It knows how large the first trials were and how
    /// they looked, and what most games look like at other quantizers and sizes.
    pub fn guess(&self, rate: f64) -> Choice {
        let mut both = vec![self.usually(false, rate)];
        if self.may_halve() {
            both.push(self.usually(true, rate));
        }
        pick(&both).1
    }

    fn may_halve(&self) -> bool {
        self.range.halves && self.meter.movement() > 0.0
    }

    /// The best place on the ladder for most games.
    fn usually(&self, half: bool, rate: f64) -> (usize, Choice) {
        let seen: Vec<_> = self
            .ladder
            .iter()
            .enumerate()
            .map(|(at, &lines)| {
                let level = self.level(lines, half, rate).max(FINEST);
                let score = odds(usual(level, lines, self.range.view)) + self.at(lines, half).1;
                let quality = score_of(score) * self.smooth(half);
                let choice = Choice {
                    lines,
                    half,
                    quality,
                    level: self.level(lines, half, rate),
                };
                (at, choice)
            })
            .collect();
        pick(&seen)
    }

    fn smooth(&self, half: bool) -> f64 {
        match half {
            true => smoothness(self.meter.movement()),
            false => 1.0,
        }
    }

    /// How the largest size would look with this many kilobits per second.
    pub fn largest(&mut self, rate: f64) -> Result<Choice> {
        let trial = Trial {
            lines: self.range.lines,
            half: false,
            level: self
                .level(self.range.lines, false, rate)
                .clamp(FINEST, COARSEST),
        };
        let quality = match self.meter.readings(&[trial])?.as_deref() {
            Some([reading]) => self.quality(&trial, reading, rate),
            _ => 0.0,
        };
        Ok(Choice {
            lines: trial.lines,
            half: false,
            quality,
            level: self.level(trial.lines, false, rate),
        })
    }

    /// The best way to spend this many kilobits per second.
    pub fn best(&mut self, rate: f64) -> Result<Choice> {
        let last = self.ladder.len() - 1;
        let mut seen: Vec<(usize, Choice)> = Vec::new();
        let mut next: Vec<(usize, bool)> = Vec::new();
        if self.level(self.range.lines, false, rate) <= PLENTY {
            next.push((0, false));
        } else {
            let (middle, _) = self.usually(false, rate);
            next.extend((middle.saturating_sub(1)..=(middle + 1).min(last)).map(|at| (at, false)));
            if self.may_halve() {
                next.push((self.usually(true, rate).0, true));
            }
        }
        for _ in 0..self.range.rounds {
            if next.is_empty() {
                break;
            }
            let trials: Vec<_> = next
                .iter()
                .map(|&(at, half)| Trial {
                    lines: self.ladder[at],
                    half,
                    level: self
                        .level(self.ladder[at], half, rate)
                        .clamp(FINEST, COARSEST),
                })
                .collect();
            let Some(readings) = self.meter.readings(&trials)? else {
                return Ok(self.guess(rate));
            };
            for ((&(at, half), trial), reading) in next.iter().zip(&trials).zip(readings) {
                let quality = self.quality(trial, &reading, rate);
                let lines = trial.lines;
                seen.push((
                    at,
                    Choice {
                        lines,
                        half,
                        quality,
                        level: self.level(lines, half, rate),
                    },
                ));
            }
            let (at, best) = pick(&seen);
            next.clear();
            if self.level(self.ladder[at], best.half, rate) <= PLENTY {
                break;
            }
            let known = |place: usize| {
                seen.iter()
                    .any(|(at, choice)| *at == place && choice.half == best.half)
            };
            let up = at > 0 && !known(at - 1);
            let down = at < last && !known(at + 1);
            // With only one way to go, two steps at once save a round.
            let far = if up && down { 1 } else { 2 };
            for step in 1..=far {
                if up && at >= step {
                    next.push((at - step, best.half));
                }
                if down && at + step <= last {
                    next.push((at + step, best.half));
                }
            }
        }
        Ok(pick(&seen).1)
    }

    fn quality(&self, trial: &Trial, reading: &Reading, rate: f64) -> f64 {
        if self.level(trial.lines, trial.half, rate) > COARSEST {
            // No encoder makes it that small, however it looks.
            return reading.score * 0.1;
        }
        // The trial never hits the rate exactly.
        moved(reading.score, rate / reading.rate.max(0.1)) * self.smooth(trial.half)
    }

    /// The lowest rate that reaches `floor`, if `rate` gives `quality`.
    pub fn lowest(&mut self, rate: f64, quality: f64, floor: f64) -> Result<f64> {
        let mut near = (rate, quality);
        if quality < floor {
            // It has to be right when the user is asked to decide, so it is measured again there.
            for _ in 0..2 {
                let rate = near.0 * factor(near.1, floor);
                near = (rate, self.best(rate)?.quality);
                if (near.1 - floor).abs() < 1.5 {
                    break;
                }
            }
        }
        Ok(near.0 * factor(near.1, floor))
    }
}

/// What VMAF says about most games at this quantizer and size. The numbers fit nine recordings with an average
/// error of 7 points.
pub fn usual(level: f64, lines: u32, view: u32) -> f64 {
    let small = 1.0 - (f64::from(lines) / f64::from(view.max(1))).min(1.0);
    let blocks = 1.0 / (1.0 + ((level + 10.9 * small - 40.9) / 7.25).exp());
    100.0 * blocks * (1.0 - small.powf(2.46))
}

/// What is left of the quality with half of the pictures. A little movement in a still picture is noticed too.
pub fn smoothness(movement: f64) -> f64 {
    1.0 - JERK * movement.clamp(0.0, 1.0).powf(0.4)
}

/// The best one, or a larger one that looks the same.
fn pick(seen: &[(usize, Choice)]) -> (usize, Choice) {
    let top = seen
        .iter()
        .map(|(_, choice)| choice.quality)
        .fold(0.0, f64::max);
    seen.iter()
        .filter(|(_, choice)| choice.quality >= top - SAME)
        .min_by_key(|(at, choice)| (choice.half, *at))
        .copied()
        .unwrap_or_default()
}

/// How a score changes when there are `times` as many bits. Scores follow an S-curve over the logarithm of
/// the rate. Its slope was measured on recordings of games.
pub fn moved(score: f64, times: f64) -> f64 {
    score_of(odds(score) + times.max(1e-6).ln() * SLOPE)
}

const SLOPE: f64 = 0.95;

/// How many times the bits are needed to go from one score to another.
fn factor(from: f64, to: f64) -> f64 {
    ((odds(to) - odds(from)) / SLOPE).exp()
}

/// The place of a score on the S-curve.
pub fn odds(score: f64) -> f64 {
    let share = score.clamp(0.5, 99.5) / 100.0;
    (share / (1.0 - share)).ln()
}

pub fn score_of(odds: f64) -> f64 {
    100.0 / (1.0 + (-odds).exp())
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// An encoder with the habits of a real one.
    pub struct Model {
        /// Kilobits per second at 720 lines, 60 pictures and quantizer 32.
        pub hardness: f64,
        /// How much is lost by making it smaller, 0 to 1.
        pub detail: f64,
        pub movement: f64,
        pub view: f64,
        pub calls: usize,
        /// It can compare pictures.
        pub sees: bool,
    }

    impl Model {
        pub fn new(hardness: f64, detail: f64, movement: f64) -> Self {
            Self {
                hardness,
                detail,
                movement,
                view: 1080.0,
                calls: 0,
                sees: true,
            }
        }

        fn rate(&self, trial: &Trial) -> f64 {
            let size = (f64::from(trial.lines) / 720.0).powf(1.5);
            let half = if trial.half { 0.65 } else { 1.0 };
            self.hardness * size * half * (-0.12 * (trial.level - 32.0)).exp()
        }

        fn score(&self, trial: &Trial) -> f64 {
            let small = 1.0 - (f64::from(trial.lines) / self.view).min(1.0);
            let sharp = 1.0 - self.detail * small.powf(2.0);
            // The same quantizer hurts small pictures more, because they are shown larger.
            let blocks = 1.0 / (1.0 + ((trial.level + 11.0 * small - 41.0) / 7.0).exp());
            100.0 * sharp * blocks
        }
    }

    impl Meter for Model {
        fn rates(&mut self, trials: &[Trial]) -> Result<Vec<f64>> {
            self.calls += 1;
            Ok(trials.iter().map(|trial| self.rate(trial)).collect())
        }

        fn readings(&mut self, trials: &[Trial]) -> Result<Option<Vec<Reading>>> {
            self.calls += 1;
            assert!(!trials.is_empty() && trials.len() <= 4);
            let read = |trial| Reading {
                rate: self.rate(trial),
                score: self.score(trial),
            };
            Ok(self.sees.then(|| trials.iter().map(read).collect()))
        }

        fn movement(&self) -> f64 {
            self.movement
        }
    }

    const FULL: Range = Range {
        lines: 1080,
        rounds: 3,
        view: 1080,
        halves: true,
    };

    fn best(model: &mut Model, range: Range, rate: f64) -> Choice {
        Search::new(model, range).unwrap().best(rate).unwrap()
    }

    #[test]
    fn it_finds_what_trying_everything_finds() {
        for hardness in [300.0, 1500.0, 6000.0] {
            for detail in [0.7, 1.0, 1.4] {
                for rate in [300.0, 900.0, 2500.0, 8000.0] {
                    let mut model = Model::new(hardness, detail, 0.7);
                    let found = best(&mut model, FULL, rate);
                    let mut top: f64 = 0.0;
                    for lines in [1080]
                        .into_iter()
                        .chain(LADDER)
                        .filter(|lines| *lines <= 1080)
                    {
                        for half in [false, true] {
                            let mut trial = Trial {
                                lines,
                                half,
                                level: 32.0,
                            };
                            trial.level += (model.rate(&trial) / rate).ln() / 0.12;
                            if trial.level <= COARSEST {
                                let smooth = if half { smoothness(0.7) } else { 1.0 };
                                top = top.max(model.score(&trial) * smooth);
                            }
                        }
                    }
                    // Far below what anybody accepts, the exact size does not matter.
                    assert!(
                        found.quality > top - 3.5 || found.quality.max(top) < 40.0,
                        "{hardness} {detail} {rate}: {found:?} but {top:.1} is possible"
                    );
                    assert!(model.calls <= 4);
                }
            }
        }
    }

    #[test]
    fn more_bits_never_look_worse() {
        for hardness in [200.0, 2000.0, 20000.0] {
            let mut last = 0.0;
            for step in 0..14 {
                let rate = 60.0 * 1.6f64.powi(step);
                let quality = best(&mut Model::new(hardness, 0.6, 0.5), FULL, rate).quality;
                assert!(
                    quality >= last - 2.0,
                    "{hardness} {rate}: {quality} after {last}"
                );
                last = quality;
            }
        }
    }

    #[test]
    fn plenty_of_bits_keep_the_source() {
        let mut model = Model::new(500.0, 0.6, 0.5);
        let choice = best(&mut model, FULL, 20_000.0);
        assert_eq!((choice.lines, choice.half), (1080, false));
        // One look is enough then.
        assert_eq!(model.calls, 2);
    }

    #[test]
    fn without_eyes_it_still_finds_something_sensible() {
        for hardness in [300.0, 1500.0, 6000.0] {
            for rate in [500.0, 2500.0, 8000.0] {
                let seen = best(&mut Model::new(hardness, 0.6, 0.7), FULL, rate);
                let mut blind = Model::new(hardness, 0.6, 0.7);
                blind.sees = false;
                let guessed = best(&mut blind, FULL, rate);
                // The sizes can differ where the hill is flat, but it must not cost much.
                let trial = Trial {
                    lines: guessed.lines,
                    half: guessed.half,
                    level: guessed.level.max(FINEST),
                };
                let smooth = if guessed.half { smoothness(0.7) } else { 1.0 };
                let real = blind.score(&trial) * smooth;
                assert!(
                    real > seen.quality - 6.0,
                    "{hardness} {rate}: {guessed:?} is {real}, {seen:?}"
                );
            }
        }
    }

    #[test]
    fn hard_clips_get_smaller() {
        let easy = best(&mut Model::new(400.0, 0.6, 0.5), FULL, 1500.0);
        let hard = best(&mut Model::new(9000.0, 0.6, 0.5), FULL, 1500.0);
        assert!(hard.lines < easy.lines && hard.quality < easy.quality);
    }

    #[test]
    fn a_still_picture_keeps_its_frame_rate_and_size() {
        let mut model = Model::new(3.0, 0.8, 0.0);
        let choice = best(&mut model, FULL, 400.0);
        assert_eq!((choice.lines, choice.half), (1080, false));
    }

    #[test]
    fn it_never_goes_above_the_source() {
        for lines in [2, 90, 144, 360, 486, 720, 1440, 2160] {
            for rate in [1.0, 500.0, 1e6] {
                let range = Range {
                    lines,
                    rounds: 3,
                    view: 1080,
                    halves: false,
                };
                let choice = best(&mut Model::new(3000.0, 0.5, 1.0), range, rate);
                assert!(choice.lines <= lines && !choice.half);
                assert!(choice.quality.is_finite());
            }
        }
    }

    #[test]
    fn the_lowest_rate_is_just_good_enough() {
        for hardness in [1000.0, 8000.0] {
            let mut model = Model::new(hardness, 0.6, 0.5);
            let mut search = Search::new(&mut model, FULL).unwrap();
            let bad = search.best(200.0).unwrap();
            assert!(bad.quality < 45.0);
            let rate = search.lowest(200.0, bad.quality, 45.0).unwrap();
            let quality = search.best(rate).unwrap().quality;
            assert!((40.0..52.0).contains(&quality), "{hardness}: {quality}");
        }
    }

    #[test]
    fn scores_move_with_the_bits() {
        assert!((moved(50.0, 1.0) - 50.0).abs() < 1e-9);
        assert!(moved(50.0, 2.0) > 60.0 && moved(50.0, 0.5) < 40.0);
        let times = factor(40.0, 70.0);
        assert!((moved(40.0, times) - 70.0).abs() < 1e-6);
    }
}
