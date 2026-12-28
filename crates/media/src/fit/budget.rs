//! Where the bytes of a file go.

/// Longest time between key frames in a finished file, in seconds.
pub const KEY_INTERVAL: f64 = 5.0;

/// The most bytes that a file may have. A megabyte is 1,000,000 bytes: Discord's documentation counts in MiB,
/// which are larger, and other places count like this, so this is right for all of them.
pub fn limit(target_mb: f32, margin: f32) -> u64 {
    let share = 1.0 - f64::from(margin.clamp(0.0, 0.5));
    (f64::from(target_mb.max(0.0)) * 1e6 * share) as u64
}

/// Kilobits per second for the sound when everything together may have `total`. Clean sound matters, but in a
/// tiny file the pictures need it more.
pub fn sound_rate(total: f64) -> u32 {
    const STEPS: [u32; 7] = [48, 64, 80, 96, 128, 160, 192];
    let share = match total {
        ..600.0 => 0.12,
        ..2000.0 => 0.09,
        _ => 0.06,
    };
    let wanted = total * share;
    STEPS
        .into_iter()
        .rev()
        .find(|&step| f64::from(step) <= wanted)
        .unwrap_or(STEPS[0])
}

/// Bytes of an MP4 that are neither pictures nor sound. Its tables hold a line for every picture and every
/// piece of sound. A little too much is assumed, because a second try costs far more than a few bytes.
pub fn container(duration: f64, fps: f64, sound: bool) -> u64 {
    let pictures = duration * fps * 17.0;
    let sound = if sound { duration * 47.0 * 15.0 } else { 0.0 };
    (3000.0 + pictures + sound) as u64
}

/// Kilobits per second that are left for the pictures. 0 if there is no room at all.
pub fn picture_rate(limit: u64, duration: f64, fps: f64, sound_bytes: u64) -> f64 {
    let rest = container(duration, fps, sound_bytes > 0) + sound_bytes;
    limit.saturating_sub(rest) as f64 * 8.0 / 1000.0 / duration.max(0.05)
}

/// What to do after looking at the real size of a file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Next {
    Keep,
    /// Encode the pictures again with this rate.
    Again(f64),
}

/// Decides after some encodings of the same pictures. `known` has the rate that was asked for and the bytes that
/// came out, for each of them and in order. `room` is what the pictures may have at most.
pub fn correct(known: &[(f64, u64)], room: u64) -> Next {
    let Some(&(asked, got)) = known.last() else {
        return Next::Keep;
    };
    let tries = known.len();
    let room = room.max(1) as f64;
    let used = got as f64 / room;
    let aim = if used > 1.0 {
        // Aim lower every time, so that it ends.
        [0.975, 0.95, 0.85, 0.6, 0.3][(tries - 1).min(4)]
    } else if used < 0.93 && tries < 2 || used < 0.9 && tries < 3 || used < 0.8 && tries < 4 {
        // Too small is a pity but not wrong, so it only gets another chance if a lot is left.
        0.975
    } else {
        return Next::Keep;
    };
    // Encoders do not follow the rate exactly. Two results show how this one does with this clip, best if the
    // right rate lies between them.
    let other = known[..tries - 1]
        .iter()
        .filter(|(rate, _)| (rate / asked).ln().abs() > 0.01)
        .min_by(|a, b| {
            let far = |bytes: u64| {
                let there = bytes as f64 / room;
                let same_side = (there > 1.0) == (used > 1.0);
                there.max(1e-6).ln().abs() + if same_side { 100.0 } else { 0.0 }
            };
            far(a.1).total_cmp(&far(b.1))
        });
    let follows = other.map_or(1.0, |(rate, bytes)| {
        let slope = (*bytes as f64 / got as f64).ln() / (rate / asked).ln();
        if slope.is_finite() {
            slope.clamp(0.4, 8.0)
        } else {
            1.0
        }
    });
    let change = (aim / used.max(1e-6)).powf(1.0 / follows);
    Next::Again(asked * change.clamp(0.05, 20.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_margin_stays_free() {
        assert_eq!(limit(10.0, 0.03), 9_700_000);
        assert_eq!(limit(10.0, 0.0), 10_000_000);
        assert_eq!(limit(-1.0, 0.0), 0);
    }

    #[test]
    fn sound_gets_a_sensible_share() {
        assert_eq!(sound_rate(100.0), 48);
        assert_eq!(sound_rate(440.0), 48);
        assert_eq!(sound_rate(1300.0), 96);
        assert_eq!(sound_rate(2700.0), 160);
        assert_eq!(sound_rate(50_000.0), 192);
        let rates: Vec<_> = (1..400)
            .map(|step| sound_rate(f64::from(step) * 25.0))
            .collect();
        assert!(rates.iter().all(|rate| (48..=192).contains(rate)));
    }

    #[test]
    fn everything_together_stays_below_the_limit() {
        for duration in [0.1, 3.0, 60.0, 600.0, 36_000.0] {
            for limit in [100_000, 9_700_000, 485_000_000] {
                let sound = (duration * 12_000.0) as u64;
                let rate = picture_rate(limit, duration, 60.0, sound);
                let pictures = (rate * 125.0 * duration) as u64;
                if rate > 0.0 {
                    assert!(pictures + sound + container(duration, 60.0, true) <= limit);
                }
            }
        }
    }

    /// Runs the loop with an encoder that misses its aim.
    fn encode_until_right(room: u64, miss: impl Fn(u32, f64) -> f64) -> (u64, u32) {
        let mut asked = 1000.0;
        let mut known = Vec::new();
        for tries in 1.. {
            let got = (asked * miss(tries, asked) * room as f64 / 1000.0) as u64;
            known.push((asked, got));
            match correct(&known, room) {
                Next::Keep => return (got, tries),
                Next::Again(rate) => asked = rate,
            }
            assert!(tries < 8);
        }
        unreachable!()
    }

    #[test]
    fn the_size_is_corrected_and_never_too_large() {
        let room = 9_000_000;
        for miss in [0.4, 0.8, 0.93, 0.99, 1.02, 1.1, 1.5, 3.0] {
            let (got, tries) = encode_until_right(room, |_, _| miss);
            assert!(got <= room && tries <= 2, "{miss}: {got} after {tries}");
            assert!(got as f64 >= room as f64 * 0.93, "{miss}: {got}");
        }
        // One that gives far less for a little less.
        let (got, tries) = encode_until_right(room, |_, asked| 1.1 * (asked / 1000.0).powf(0.7));
        assert!(
            got <= room && got as f64 > room as f64 * 0.92 && tries <= 3,
            "{got} {tries}"
        );
        // One that falls off a cliff.
        let cliff = |_, asked: f64| 1.3 * (asked / 1000.0).powf(4.0);
        let (got, tries) = encode_until_right(room, cliff);
        assert!(
            got <= room && got as f64 > room as f64 * 0.8 && tries <= 3,
            "{got} {tries}"
        );
        // One that drifts in the wrong direction every time still ends below.
        let (got, tries) = encode_until_right(room, |tries, _| 1.04f64.powi(tries as i32));
        assert!(got <= room && tries <= 4);
        // One that cannot make anything small enough at first.
        let (got, _) = encode_until_right(room, |_, asked| if asked < 700.0 { 1.0 } else { 2.0 });
        assert!(got <= room);
    }

    #[test]
    fn easy_clips_that_stay_small_are_kept() {
        let (_, tries) = encode_until_right(1_000_000, |_, asked| 200.0 / asked);
        assert_eq!(tries, 4);
    }
}
