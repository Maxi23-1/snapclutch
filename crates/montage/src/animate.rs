//! Numbers that change over time. `PREVIEW.md` has the same rules in words.

use crate::{Animated, Ease};

impl Ease {
    /// Share of the way to the next key, for a share of the time. Some go beyond 1 on their way.
    pub fn at(self, t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        let back = 1.0 - t;
        match self {
            Ease::Hold => {
                if t < 1.0 {
                    0.0
                } else {
                    1.0
                }
            }
            Ease::Linear => t,
            Ease::In => t * t * t,
            Ease::Out => 1.0 - back * back * back,
            Ease::InOut if t < 0.5 => 4.0 * t * t * t,
            Ease::InOut => 1.0 - 4.0 * back * back * back,
            Ease::Back => 1.0 - 2.7 * back * back * back + 1.7 * back * back,
            Ease::Bounce => bounce(t),
            Ease::Elastic if t == 0.0 || t == 1.0 => t,
            Ease::Elastic => {
                let turn = (10.0 * t - 0.75) * std::f64::consts::TAU / 3.0;
                1.0 + (-10.0 * t).exp2() * turn.sin()
            }
        }
    }
}

/// Falls once and jumps up three times, each time to a quarter of the height before.
fn bounce(t: f64) -> f64 {
    /// The whole way takes 2.75 times as long as half a jump of the first size.
    const FALL: f64 = 2.75;
    let t = t * FALL;
    let (middle, floor) = match t {
        t if t < 1.0 => (0.0, 0.0),
        t if t < 2.0 => (1.5, 0.75),
        t if t < 2.5 => (2.25, 0.9375),
        _ => (2.625, 0.984_375),
    };
    (t - middle) * (t - middle) + floor
}

impl Animated {
    pub fn keyed(keys: impl IntoIterator<Item = (f64, f32, Ease)>) -> Self {
        let keys: Vec<_> = keys
            .into_iter()
            .map(|(at, value, ease)| crate::Key { at, value, ease })
            .collect();
        Self {
            value: keys.first().map_or(0.0, |key| key.value),
            keys,
        }
    }

    /// `at` is in seconds after the start of the clip.
    pub fn at(&self, at: f64) -> f32 {
        self.mix(at, |a, b, share| {
            (a as f64 + (b as f64 - a as f64) * share) as f32
        })
    }

    /// For colours as 0xRRGGBB: each part goes its own way.
    pub fn color_at(&self, at: f64) -> f32 {
        self.mix(at, |a, b, share| {
            let part = |shift: u32| {
                let of = |value: f32| ((value as u32 >> shift) & 255) as f64;
                let mixed = of(a) + (of(b) - of(a)) * share;
                (mixed.round().clamp(0.0, 255.0) as u32) << shift
            };
            (part(16) | part(8) | part(0)) as f32
        })
    }

    fn mix(&self, at: f64, mix: impl Fn(f32, f32, f64) -> f32) -> f32 {
        let next = self.keys.partition_point(|key| key.at <= at);
        match (
            next.checked_sub(1).map(|i| self.keys[i]),
            self.keys.get(next),
        ) {
            (Some(a), Some(b)) => mix(a.value, b.value, a.ease.at((at - a.at) / (b.at - a.at))),
            (Some(key), None) => key.value,
            (None, Some(key)) => key.value,
            (None, None) => self.value,
        }
    }

    pub fn is_still(&self) -> bool {
        self.keys
            .windows(2)
            .all(|pair| pair[0].value == pair[1].value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Ease; 8] = [
        Ease::Hold,
        Ease::Linear,
        Ease::In,
        Ease::Out,
        Ease::InOut,
        Ease::Back,
        Ease::Bounce,
        Ease::Elastic,
    ];

    #[test]
    fn every_ease_begins_at_nothing_and_ends_at_all() {
        for ease in ALL {
            assert!(ease.at(0.0).abs() < 1e-9, "{ease:?}");
            assert!((ease.at(1.0) - 1.0).abs() < 1e-9, "{ease:?}");
            assert_eq!(ease.at(7.0), ease.at(1.0));
        }
    }

    #[test]
    fn no_ease_jumps_except_hold() {
        for ease in ALL.into_iter().skip(1) {
            for step in 0..1000 {
                let t = step as f64 / 1000.0;
                let jump = (ease.at(t + 0.001) - ease.at(t)).abs();
                assert!(jump < 0.03, "{ease:?} at {t}: {jump}");
            }
        }
    }

    #[test]
    fn the_value_stays_before_the_first_and_after_the_last_key() {
        let line = Animated::keyed([(1.0, 10.0, Ease::Linear), (3.0, 20.0, Ease::Linear)]);
        assert_eq!(line.at(-1.0), 10.0);
        assert_eq!(line.at(2.0), 15.0);
        assert_eq!(line.at(9.0), 20.0);
        assert_eq!(Animated::still(4.0).at(2.0), 4.0);
    }

    #[test]
    fn two_keys_at_one_moment_make_a_jump() {
        let line = Animated::keyed([
            (0.0, 0.0, Ease::Linear),
            (1.0, 1.0, Ease::Linear),
            (1.0, 5.0, Ease::Linear),
        ]);
        assert!((line.at(0.999) - 0.999).abs() < 1e-6);
        assert_eq!(line.at(1.0), 5.0);
    }

    #[test]
    fn colours_mix_by_their_parts() {
        let line = Animated::keyed([
            (0.0, 0xff0000 as f32, Ease::Linear),
            (1.0, 0x0000ff as f32, Ease::Linear),
        ]);
        assert_eq!(line.color_at(0.5) as u32, 0x800080);
    }
}
