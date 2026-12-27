//! Picks pictures from a game that runs faster than the recording.

use snapclutch_replay::Time;

/// A grid of moments at which the recording wants a picture. The grid keeps its rhythm while the game is fast
/// and gives in while the game is slow, so a slow game loses nothing.
pub struct Pacer {
    interval: Time,
    next: Time,
}

impl Pacer {
    pub fn new(fps: u32) -> Self {
        Self {
            interval: 1_000_000_000 / fps.max(1) as Time,
            next: 0,
        }
    }

    pub fn interval(&self) -> Time {
        self.interval
    }

    /// Nanoseconds until the next picture is wanted. A picture may be a quarter early, or a game with the
    /// same speed as the recording would lose pictures to its own jitter.
    pub fn wait(&self, now: Time) -> Time {
        (self.next - self.interval / 4 - now).max(0)
    }

    pub fn took(&mut self, now: Time) {
        // The second value ends the catching up after a pause. Without it a fast game would be recorded
        // at full speed until the grid is back in the present.
        self.next = (self.next + self.interval).max(now + self.interval * 3 / 4);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Times of the pictures that are taken from a source with this many pictures per second. A picture waits
    /// until it is taken, and what comes in the meantime is lost.
    fn take(source: f64, fps: u32, seconds: f64) -> Vec<f64> {
        const START: Time = 5_000_000_000;
        let mut pacer = Pacer::new(fps);
        let mut taken = Vec::new();
        let mut now = START;
        while now < START + (seconds * 1e9) as Time {
            let index = ((now - START) as f64 / 1e9 * source).floor() + 1.0;
            let picture = START + (index / source * 1e9) as Time;
            now = picture.max(now + 1);
            now += pacer.wait(now);
            pacer.took(now);
            taken.push(picture as f64 / 1e9);
        }
        taken
    }

    #[test]
    fn keeps_every_picture_of_a_slower_or_equal_game() {
        for source in [24.0, 59.94, 60.0] {
            let expected = (source * 10.0) as usize;
            assert!(take(source, 60, 10.0).len() >= expected - 1, "{source}");
        }
    }

    #[test]
    fn a_faster_game_gives_the_asked_rate_evenly() {
        for source in [75.0, 144.0, 180.0, 500.0] {
            let taken = take(source, 60, 10.0);
            let rate = taken.len() as f64 / 10.0;
            assert!((59.0..=60.5).contains(&rate), "{source}: {rate}");
            let longest = taken.windows(2).map(|t| t[1] - t[0]).fold(0.0, f64::max);
            assert!(
                longest <= 1.0 / 60.0 + 1.0 / source + 1e-6,
                "{source}: {longest}"
            );
        }
    }

    #[test]
    fn does_not_catch_up_after_a_pause() {
        let mut pacer = Pacer::new(60);
        pacer.took(0);
        let now = 60_000_000_000;
        pacer.took(now);
        assert!(pacer.wait(now + 1_000_000) > 0);
    }
}
