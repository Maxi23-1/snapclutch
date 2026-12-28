//! Keeps the parts of a clip on one level, and all of them together below the limit.
//!
//! A clip is encoded in parts. Nobody knows exactly how many bytes a part will take, but every finished one says
//! more about the others. So the level of each part is chosen when it starts, and at the end only a few parts
//! have to be made again, if any. Nothing in here runs a program.

/// How the logarithm of the size shrinks with every level of NVENC. It was between 0.108 and 0.137 on 13 recordings.
pub const SLOPE: f64 = 0.12;
/// The level that all estimates are for.
pub const USUAL: f64 = 36.0;
/// Pictures at this level look like the source. More bytes are no goal then.
pub const CLEAN: f64 = 22.0;
const COARSEST: f64 = 51.0;
/// Share of the room to aim for.
const AIM: f64 = 0.96;
/// The same when the sizes are known well, because the parts were made before.
const SURE_AIM: f64 = 0.978;
/// Less than this is a pity at the usual level. The better a clip looks anyway, the less it matters, and making a
/// part of a short clip again takes no time.
const ENOUGH: f64 = 0.935;
const EASIER: f64 = 0.025;
/// How far one part may be from the level that would be right for all, to make up for the others.
const REACH: f64 = 1.5;
/// Parts that differ by more than this would look different.
const UNEVEN: f64 = 3.2;
/// Times that parts may be made again.
const ROUNDS: u32 = 4;

/// One part: how large it may get, and what is known.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Piece {
    /// Logarithm of the bytes at the usual level, as it was guessed.
    guess: f64,
    /// Of the latest try.
    level: Option<f64>,
    bytes: Option<f64>,
    /// While it is made: how much of it is done, and the logarithm of what it will take at the usual level.
    hint: Option<(f64, f64)>,
}

impl Piece {
    /// What it certainly takes at the usual level.
    fn known(&self) -> Option<f64> {
        Some(self.bytes?.ln() + SLOPE * (self.level? - USUAL))
    }
}

#[derive(Clone, Debug)]
pub struct Pace {
    pieces: Vec<Piece>,
    room: f64,
    todo: Vec<(usize, Option<f64>)>,
    rounds: u32,
}

/// What to do when no part is left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    Good,
    /// Some parts wait again.
    Again,
    /// Even the coarsest pictures take too much room.
    TooLarge,
}

impl Pace {
    /// `guesses` are the bytes that each part would take at the usual level.
    pub fn new(guesses: &[f64], room: f64) -> Self {
        let pieces = guesses.iter().map(|guess| Piece {
            guess: guess.max(1.0).ln(),
            level: None,
            bytes: None,
            hint: None,
        });
        let mut order = spread(guesses.len());
        // What the hardest part takes says the most, and it should not be the last one that runs.
        if let Some(hardest) = (0..guesses.len()).max_by(|&a, &b| guesses[a].total_cmp(&guesses[b]))
        {
            order.retain(|index| *index != hardest);
            order.insert(0, hardest);
        }
        // The next one to start is the last of the list.
        let todo = order.into_iter().rev();
        Self {
            pieces: pieces.collect(),
            room: room.max(1.0),
            todo: todo.map(|index| (index, None)).collect(),
            rounds: 0,
        }
    }

    /// Better guesses than the ones before.
    pub fn learn(&mut self, guesses: &[f64]) {
        for (piece, guess) in self.pieces.iter_mut().zip(guesses) {
            piece.guess = guess.max(1.0).ln();
        }
    }

    pub fn set_room(&mut self, room: f64) {
        self.room = room.max(1.0);
    }

    /// Logarithm of the bytes of every part at the usual level, as far as it is known by now.
    fn beliefs(&self) -> Vec<f64> {
        // All guesses are wrong in the same direction, more or less.
        let (mut sum, mut weights, mut squares) = (0.0, 0.0, 0.0);
        for piece in &self.pieces {
            if let Some(known) = piece.known() {
                let weight = piece.guess.exp();
                sum += (known - piece.guess) * weight;
                weights += weight;
                squares += weight * weight;
            }
        }
        let shift = match weights > 0.0 {
            true => {
                let count = weights * weights / squares;
                sum / weights * count / (count + 0.7)
            }
            false => 0.0,
        };
        let believe = |piece: &Piece| {
            let guess = piece.guess + shift;
            piece.known().unwrap_or(match piece.hint {
                Some((share, hint)) => guess + (hint - guess) * share.sqrt(),
                None => guess,
            })
        };
        self.pieces.iter().map(believe).collect()
    }

    /// The one level at which all parts together fill the room.
    pub fn even(&self) -> f64 {
        let all: f64 = self.beliefs().iter().map(|size| size.exp()).sum();
        level_for(all, self.room * AIM)
    }

    /// The next part to encode, and its level.
    pub fn next(&mut self) -> Option<(usize, f64)> {
        let (index, wanted) = self.todo.pop()?;
        let level = wanted.unwrap_or_else(|| {
            let beliefs = self.beliefs();
            let open = |at: usize| at == index || self.todo.iter().any(|(other, _)| *other == at);
            let (mut free, mut taken) = (0.0, 0.0);
            for (at, (piece, belief)) in self.pieces.iter().zip(&beliefs).enumerate() {
                match (open(at), piece.bytes, piece.level) {
                    (false, Some(bytes), _) => taken += bytes,
                    (false, None, Some(level)) => taken += (belief - SLOPE * (level - USUAL)).exp(),
                    _ => free += belief.exp(),
                }
            }
            let even = self.even();
            level_for(free, self.room * AIM - taken).clamp(even - REACH, even + REACH)
        });
        let level = level.clamp(CLEAN, COARSEST);
        self.pieces[index].level = Some(level);
        self.pieces[index].bytes = None;
        self.pieces[index].hint = None;
        Some((index, level))
    }

    /// A part that is not finished has this many bytes already.
    pub fn progress(&mut self, index: usize, share: f64, bytes: u64) {
        let piece = &mut self.pieces[index];
        if let (Some(level), 0.1..) = (piece.level, share) {
            let whole = (bytes.max(1) as f64 / share).ln();
            piece.hint = Some((share.min(1.0), whole + SLOPE * (level - USUAL)));
        }
    }

    pub fn finished(&mut self, index: usize, bytes: u64) {
        self.pieces[index].bytes = Some(bytes.max(1) as f64);
    }

    /// It has to be made again as it was, because something went wrong.
    pub fn failed(&mut self, index: usize) {
        self.todo.push((index, self.pieces[index].level));
    }

    pub fn total(&self) -> f64 {
        self.pieces.iter().filter_map(|piece| piece.bytes).sum()
    }

    /// Looks at the result once all parts are there.
    pub fn judge(&mut self) -> Verdict {
        let total = self.total();
        let even = self.even().clamp(CLEAN, COARSEST);
        let level = |index: usize| self.pieces[index].level.unwrap_or(even);
        let over = total > self.room;
        let odd = (0..self.pieces.len()).any(|index| (level(index) - even).abs() > UNEVEN);
        let long = ((self.pieces.len() as f64 - 3.0) / 4.0).clamp(0.0, 1.0);
        let enough = (ENOUGH - EASIER * long * (USUAL - even)).clamp(0.6, ENOUGH);
        let small = total < self.room * enough && even > CLEAN + 0.1;
        // Whatever is only a pity gets one more chance.
        if !(over || (odd || small) && self.rounds < 2) {
            return Verdict::Good;
        }
        self.rounds += 1;
        let coarsest = (0..self.pieces.len()).all(|index| level(index) >= COARSEST);
        if over && (coarsest || self.rounds > ROUNDS) {
            return Verdict::TooLarge;
        }
        // The parts that are furthest away in the wrong direction come first.
        let up = total > self.room * SURE_AIM;
        let wrong = |index: usize| match up {
            true => even - level(index),
            false => level(index) - even,
        };
        let mut order: Vec<_> = (0..self.pieces.len()).collect();
        order.sort_by(|&a, &b| wrong(b).total_cmp(&wrong(a)));
        let beliefs = self.beliefs();
        // Aim lower every time, so that it ends.
        let aim = self.room * (SURE_AIM - 0.02 * f64::from(self.rounds - 1));
        let (mut rest, mut free) = (total, 0.0);
        let mut chosen = Vec::new();
        let mut new = even;
        for index in order {
            chosen.push(index);
            rest -= self.pieces[index].bytes.unwrap_or(0.0);
            free += beliefs[index].exp();
            new = level_for(free, aim - rest);
            let others_fit = (0..self.pieces.len())
                .filter(|index| !chosen.contains(index))
                .all(|index| (level(index) - even).abs() <= UNEVEN);
            if (new - even).abs() <= REACH + 0.5 && others_fit {
                break;
            }
        }
        let new = new.clamp(CLEAN, COARSEST);
        self.todo = chosen.into_iter().map(|index| (index, Some(new))).collect();
        Verdict::Again
    }

    /// The average level, weighted by how much there is to see.
    pub fn level(&self) -> f64 {
        let count = self.pieces.len().max(1) as f64;
        self.pieces
            .iter()
            .filter_map(|piece| piece.level)
            .sum::<f64>()
            / count
    }
}

/// The level that makes `usual` bytes `wanted` bytes.
pub fn level_for(usual: f64, wanted: f64) -> f64 {
    match wanted > 0.0 {
        true => USUAL + (usual.max(1.0) / wanted).ln() / SLOPE,
        false => COARSEST + 20.0,
    }
}

/// What to believe if samples say one thing and the recording another. Both are wrong by a fifth, but in ways that have
/// nothing to do with each other, so the middle is better. Some recorders fill up a fixed rate though, and then the
/// recording says nothing.
pub fn agreed(samples: f64, recording: f64) -> f64 {
    let apart = (recording.max(1e-3) / samples.max(1e-3)).ln();
    samples * (0.5 * apart / (1.0 + (apart / 1.2).powi(4))).exp()
}

/// An order in which the first ones already stand for the whole.
fn spread(count: usize) -> Vec<usize> {
    let mut order = Vec::with_capacity(count);
    let mut step = count.next_power_of_two().max(2);
    while step >= 2 {
        for index in (step / 2..count).step_by(step) {
            if !order.contains(&index) {
                order.push(index);
            }
        }
        step /= 2;
    }
    order.extend(
        (0..count)
            .step_by(2)
            .filter(|index| !order.contains(index))
            .collect::<Vec<_>>(),
    );
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_guesses_are_better_unless_one_is_absurd() {
        assert!((agreed(2517.0, 4559.0) / 3300.0 - 1.0).abs() < 0.1);
        assert!((agreed(100.0, 100.0) - 100.0).abs() < 1e-9);
        assert!((agreed(100.0, 4000.0) / 100.0 - 1.0).abs() < 0.05);
    }

    /// Numbers that look random and are the same every time.
    struct Noise(u64);

    impl Noise {
        fn next(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 33) as f64 / (1u64 << 31) as f64 * 2.0 - 1.0
        }
    }

    /// Encodes all parts, two at a time, as the real one does. Gives the share of the room and the parts made.
    fn play(pace: &mut Pace, room: f64, size: impl Fn(usize, f64) -> f64) -> (f64, usize, Verdict) {
        let mut running = Vec::new();
        let mut made = 0;
        loop {
            while running.len() < 2 {
                let Some(next) = pace.next() else { break };
                running.push(next);
            }
            if !running.is_empty() {
                let (index, level) = running.remove(0);
                pace.finished(index, size(index, level) as u64);
                made += 1;
                assert!(made < 200);
                continue;
            }
            match pace.judge() {
                Verdict::Again => {}
                verdict => return (pace.total() / room, made, verdict),
            }
        }
    }

    #[test]
    fn every_part_has_its_turn() {
        for count in 1..40 {
            let mut order = spread(count);
            assert_eq!(order.len(), count);
            order.sort_unstable();
            assert_eq!(order, (0..count).collect::<Vec<_>>());
        }
        assert_eq!(spread(8)[..3], [4, 2, 6]);
    }

    #[test]
    fn good_guesses_need_no_second_try() {
        let sizes: Vec<f64> = (0..8).map(|at| 1e6 + 4e5 * f64::from(at)).collect();
        let mut pace = Pace::new(&sizes, 12e6);
        let size = |index: usize, level: f64| sizes[index] * (-0.123 * (level - USUAL)).exp();
        let (share, made, verdict) = play(&mut pace, 12e6, size);
        assert_eq!((made, verdict), (8, Verdict::Good));
        assert!((0.94..=1.0).contains(&share), "{share}");
    }

    #[test]
    fn wrong_guesses_still_end_below_the_limit() {
        let mut noise = Noise(7);
        let (mut all, mut again, mut shares) = (0, 0, 0.0);
        for case in 0..400 {
            let count = 3 + case % 14;
            let hard = 1.2e6 * (noise.next() * 1.2).exp();
            let truth: Vec<f64> = (0..count)
                .map(|_| hard * (noise.next() * 1.2).exp())
                .collect();
            let shift = noise.next() * 0.35;
            let guesses: Vec<f64> = truth
                .iter()
                .map(|size| size * (shift + noise.next() * 0.6).exp())
                .collect();
            let slope = 0.12 + noise.next() * 0.015;
            let room = truth.iter().sum::<f64>() * (noise.next() * 0.7).exp();
            let mut pace = Pace::new(&guesses, room);
            let size = |index: usize, level: f64| truth[index] * (-slope * (level - USUAL)).exp();
            let (share, made, verdict) = play(&mut pace, room, size);
            assert_eq!(verdict, Verdict::Good, "{case}");
            // Clips that look good anyway may stay smaller.
            let least = if pace.even() > USUAL { 0.9 } else { 0.6 };
            assert!(share <= 1.0 && share > least, "{case}: {share}");
            let levels: Vec<f64> = pace.pieces.iter().filter_map(|piece| piece.level).collect();
            let far = levels.iter().copied().fold(0.0, f64::max)
                - levels.iter().copied().fold(99.0, f64::min);
            assert!(far < 2.0 * UNEVEN + 1.0, "{case}: {levels:?}");
            all += count;
            again += made - count;
            shares += share / 400.0;
        }
        assert!(again * 3 < all, "{again} of {all} were made again");
        assert!(shares > 0.94, "{shares}");
    }

    #[test]
    fn news_change_the_parts_that_are_left() {
        let mut pace = Pace::new(&[1e6; 8], 4e6);
        let first = pace.next().unwrap().1;
        pace.learn(&[2e6; 8]);
        let second = pace.next().unwrap().1;
        assert!(second > first + 4.0, "{first} {second}");
    }

    #[test]
    fn easy_clips_stay_small_and_noise_is_given_up() {
        let mut pace = Pace::new(&[1e4; 5], 9e6);
        let size = |_: usize, level: f64| 1e4 * (-0.12 * (level - USUAL)).exp();
        let (share, made, verdict) = play(&mut pace, 9e6, size);
        assert_eq!((made, verdict), (5, Verdict::Good));
        assert!(share < 0.1 && pace.level() == CLEAN);

        let mut pace = Pace::new(&[1e6; 5], 1e6);
        assert_eq!(play(&mut pace, 1e6, |_, _| 9e5).2, Verdict::TooLarge);
    }

    #[test]
    fn a_failed_part_comes_again_with_the_same_level() {
        let mut pace = Pace::new(&[1e6; 3], 3e6);
        let first = pace.next().unwrap();
        pace.failed(first.0);
        assert_eq!(pace.next(), Some(first));
    }

    #[test]
    fn a_running_part_already_says_something() {
        let mut pace = Pace::new(&[1e6; 4], 4e6);
        let (first, level) = pace.next().unwrap();
        let mut other = pace.clone();
        // Half of it took as much as all of it should.
        let expected = 1e6 * (-SLOPE * (level - USUAL)).exp();
        other.progress(first, 0.5, expected as u64);
        assert!(other.next().unwrap().1 > pace.next().unwrap().1 + 0.5);
    }
}
