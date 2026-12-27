//! Puts blocks of sound on the clock that everything shares.
//!
//! Sound devices have clocks of their own, and a loopback says nothing while nothing plays. Each block comes
//! with the moment it was heard. From that this finds out what is missing, what is too much, and by how much
//! the device's clock runs away.

use snapclutch_replay::Time;

/// Beyond this it is a gap and not a clock that drifts.
const GAP_SECONDS: f64 = 0.02;
/// Drift that is corrected, one sample at a time, which nobody hears.
const DRIFT_SECONDS: f64 = 0.0005;

pub struct Timeline {
    start: Time,
    rate: f64,
    written: u64,
    /// How far the device is ahead of what was written, in samples and without its jitter.
    drift: f64,
}

/// What to do with a block, in this order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    /// Samples of silence before it.
    pub silence: usize,
    /// Samples to leave out at its start.
    pub skip: usize,
    /// Make the rest one sample longer or shorter.
    pub stretch: i32,
}

impl Timeline {
    pub fn new(start: Time, rate: u32) -> Self {
        Self {
            start,
            rate: rate as f64,
            written: 0,
            drift: 0.0,
        }
    }

    fn samples(&self, time: Time) -> f64 {
        (time - self.start) as f64 * self.rate / 1e9
    }

    /// For a block of `length` samples whose first one was heard at `time`.
    pub fn place(&mut self, time: Time, length: usize) -> Place {
        let mut place = Place::default();
        let missing = self.samples(time) - self.written as f64;
        if missing > GAP_SECONDS * self.rate {
            place.silence = missing.round() as usize;
            self.drift = 0.0;
        } else if missing < -GAP_SECONDS * self.rate {
            place.skip = ((-missing).round() as usize).min(length);
            self.drift = 0.0;
        } else {
            // About half a second for blocks of 10 ms.
            self.drift += (missing - self.drift) * 0.02;
            if self.drift.abs() > DRIFT_SECONDS * self.rate && length > 1 {
                place.stretch = self.drift.signum() as i32;
                self.drift -= self.drift.signum();
            }
        }
        self.written += (place.silence + length - place.skip) as u64;
        self.written = self.written.saturating_add_signed(place.stretch as i64);
        place
    }

    /// Samples of silence that are due because nothing was heard until `time`.
    pub fn fill(&mut self, time: Time) -> usize {
        let missing = (self.samples(time) - self.written as f64).max(0.0) as usize;
        self.written += missing as u64;
        missing
    }
}

/// Writes `from` into `to`, which is one frame longer or shorter. Both are interleaved.
pub fn stretch(from: &[f32], to: &mut Vec<f32>, channels: usize, by: i32) {
    let frames = from.len() / channels;
    let wanted = frames.saturating_add_signed(by as isize);
    let step = (frames - 1) as f32 / (wanted.max(2) - 1) as f32;
    for index in 0..wanted {
        let at = index as f32 * step;
        let first = (at as usize).min(frames - 1);
        let second = (first + 1).min(frames - 1);
        let part = at - first as f32;
        for channel in 0..channels {
            let (a, b) = (
                from[first * channels + channel],
                from[second * channels + channel],
            );
            to.push(a + (b - a) * part);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;
    const SECOND: Time = 1_000_000_000;

    fn length(place: Place, block: usize) -> i64 {
        (place.silence + block - place.skip) as i64 + place.stretch as i64
    }

    #[test]
    fn a_clock_that_runs_away_stays_in_sync() {
        // Three times worse than bad hardware, for ten minutes, with half a millisecond of jitter.
        for error in [-300e-6, 300e-6] {
            let mut timeline = Timeline::new(0, RATE);
            let mut written = 0;
            for block in 0..60_000i64 {
                let real = block as f64 * 0.01 * (1.0 + error);
                let jitter = (block * 7919 % 100) as f64 / 100.0 * 0.0005;
                let place = timeline.place(((real + jitter) * 1e9) as Time, 480);
                assert_eq!((place.silence, place.skip), (0, 0));
                assert!(
                    (written as f64 / RATE as f64 - real).abs() < 0.003,
                    "{block}"
                );
                written += length(place, 480);
            }
        }
    }

    #[test]
    fn silence_is_filled_when_nothing_was_heard() {
        let mut timeline = Timeline::new(SECOND, RATE);
        assert_eq!(timeline.place(SECOND, 480), Place::default());
        // Two seconds later it plays again.
        let place = timeline.place(3 * SECOND, 480);
        assert_eq!(place.silence, 96_000 - 480);
        assert_eq!(place.skip, 0);
    }

    #[test]
    fn filling_too_far_is_taken_back() {
        let mut timeline = Timeline::new(0, RATE);
        assert_eq!(timeline.fill(SECOND), 48_000);
        assert_eq!(timeline.fill(SECOND / 2), 0);
        let place = timeline.place(SECOND - SECOND / 20, 4800);
        assert_eq!((place.skip, place.silence), (2400, 0));
    }

    #[test]
    fn stretching_keeps_the_ends() {
        let from: Vec<f32> = (0..20).map(|at| at as f32).collect();
        for by in [-1, 1] {
            let mut to = Vec::new();
            stretch(&from, &mut to, 2, by);
            assert_eq!(to.len(), (20 + by * 2) as usize);
            assert_eq!(to[..2], from[..2]);
            assert_eq!(to[to.len() - 2..], from[18..]);
        }
    }
}
