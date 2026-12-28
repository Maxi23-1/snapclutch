//! Tells a tap, a double tap and a hold apart. A key that only knows taps acts at once; the others wait
//! until it is clear what the user means.

use super::key::{Combo, Key};
use snapclutch_core::Gesture;
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

/// How long a key has to stay down.
const HOLD: Duration = Duration::from_millis(450);
/// How soon a second tap has to follow.
const AGAIN: Duration = Duration::from_millis(280);
/// How long keys that belong together may take to all be down. Only a tap that could become a larger combination waits
/// for this, and at most until it is let go.
const TOGETHER: Duration = Duration::from_millis(200);

/// What a combination can be used for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Uses {
    pub tap: bool,
    pub double: bool,
    pub hold: bool,
    /// More keys could make it another combination.
    pub may_grow: bool,
}

impl Uses {
    pub fn add(&mut self, gesture: Gesture) {
        match gesture {
            Gesture::Tap => self.tap = true,
            Gesture::DoubleTap => self.double = true,
            Gesture::Hold => self.hold = true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    /// Down for the first time. It is not clear yet what this will be.
    First,
    /// Up again, and waiting for a second tap.
    Between,
    /// Everything has happened, and only the release is missing.
    Over,
}

#[derive(Debug)]
struct Press {
    phase: Phase,
    uses: Uses,
    due: Option<Instant>,
}

/// Combinations that are in the middle of a gesture.
#[derive(Debug, Default)]
pub struct Gestures {
    presses: HashMap<Combo, Press>,
}

impl Gestures {
    /// Returns what has happened, and when to call [`Self::expire`] if nothing else does before.
    pub fn down(
        &mut self,
        combo: Combo,
        uses: Uses,
        now: Instant,
    ) -> (Option<Gesture>, Option<Instant>) {
        // What it grew out of was only on the way to this one.
        self.presses.retain(|other, _| !combo.outdoes(other));
        let before = self.presses.get(&combo);
        let is_second = before.is_some_and(|press| {
            press.phase == Phase::Between && press.due.is_some_and(|due| now <= due)
        });
        let (phase, happened, due) = if is_second {
            (Phase::Over, Some(Gesture::DoubleTap), None)
        } else if uses.tap && !uses.double && !uses.hold && !uses.may_grow {
            (Phase::Over, Some(Gesture::Tap), None)
        } else {
            let wait = match uses {
                Uses { hold: true, .. } => Some(HOLD),
                // A second tap decides that one, not the time.
                Uses { double: true, .. } => None,
                _ => Some(TOGETHER),
            };
            (Phase::First, None, wait.map(|wait| now + wait))
        };
        self.presses.insert(combo, Press { phase, uses, due });
        (happened, due)
    }

    /// Any of its keys was let go.
    pub fn up(&mut self, combo: Combo, now: Instant) -> (Option<Gesture>, Option<Instant>) {
        let Some(press) = self.presses.get_mut(&combo) else {
            return (None, None);
        };
        if press.phase == Phase::Between {
            // The rest of its keys follow the first one.
            return (None, None);
        }
        if press.phase == Phase::First && press.uses.double {
            press.phase = Phase::Between;
            press.due = Some(now + AGAIN);
            return (None, press.due);
        }
        let was_tap = press.phase == Phase::First && press.uses.tap;
        self.presses.remove(&combo);
        (was_tap.then_some(Gesture::Tap), None)
    }

    /// Everything that `key` is a part of.
    pub fn with_key(&self, key: Key) -> Vec<Combo> {
        let combos = self.presses.keys();
        combos
            .filter(|combo| combo.keys.contains(key))
            .copied()
            .collect()
    }

    /// The time of a combination is over, unless something happened since.
    pub fn expire(&mut self, combo: Combo, now: Instant) -> Option<Gesture> {
        let press = self.presses.get_mut(&combo)?;
        if press.due.is_none_or(|due| due > now) {
            return None;
        }
        press.due = None;
        match press.phase {
            Phase::First => {
                press.phase = Phase::Over;
                Some(if press.uses.hold {
                    Gesture::Hold
                } else {
                    Gesture::Tap
                })
            }
            Phase::Between => {
                let was_tap = press.uses.tap;
                self.presses.remove(&combo);
                was_tap.then_some(Gesture::Tap)
            }
            Phase::Over => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Setup {
        gestures: Gestures,
        start: Instant,
        combo: Combo,
        uses: Uses,
    }

    fn combo(text: &str) -> Combo {
        Combo::parse(text).unwrap()
    }

    impl Setup {
        fn new(wanted: &[Gesture]) -> Self {
            let mut uses = Uses::default();
            wanted.iter().for_each(|gesture| uses.add(*gesture));
            Self {
                gestures: Gestures::default(),
                start: Instant::now(),
                combo: combo("F8"),
                uses,
            }
        }

        fn at(&self, ms: u64) -> Instant {
            self.start + Duration::from_millis(ms)
        }

        fn down(&mut self, ms: u64) -> Option<Gesture> {
            let at = self.at(ms);
            self.gestures.down(self.combo, self.uses, at).0
        }

        fn up(&mut self, ms: u64) -> Option<Gesture> {
            let at = self.at(ms);
            self.gestures.up(self.combo, at).0
        }

        fn wait(&mut self, ms: u64) -> Option<Gesture> {
            let at = self.at(ms);
            self.gestures.expire(self.combo, at)
        }
    }

    use Gesture::*;

    #[test]
    fn a_plain_key_acts_at_once() {
        let mut key = Setup::new(&[Tap]);
        assert_eq!(key.down(0), Some(Tap));
        assert_eq!(key.up(50), None);
        assert_eq!(key.down(100), Some(Tap));
        assert_eq!(key.wait(2000), None);
    }

    #[test]
    fn a_hold_is_no_tap() {
        let mut key = Setup::new(&[Tap, Hold]);
        assert_eq!(key.down(0), None);
        assert_eq!(key.wait(200), None);
        assert_eq!(key.wait(450), Some(Hold));
        assert_eq!(key.up(900), None);
        assert_eq!(key.down(1000), None);
        assert_eq!(key.up(1100), Some(Tap));
        // The timer of the first press comes late and means nothing any more.
        assert_eq!(key.wait(1450), None);
    }

    #[test]
    fn two_taps_are_one_double_tap() {
        let mut key = Setup::new(&[Tap, DoubleTap]);
        assert_eq!((key.down(0), key.up(80)), (None, None));
        assert_eq!(key.down(200), Some(DoubleTap));
        assert_eq!((key.up(260), key.wait(600)), (None, None));
        // Only one.
        assert_eq!((key.down(1000), key.up(1080)), (None, None));
        assert_eq!(key.wait(1360), Some(Tap));
        // Too slow for a double tap: these are two taps.
        assert_eq!((key.down(2000), key.up(2050)), (None, None));
        assert_eq!(key.wait(2330), Some(Tap));
        assert_eq!((key.down(2500), key.up(2550)), (None, None));
    }

    #[test]
    fn all_three_fit_on_one_key() {
        let mut key = Setup::new(&[Tap, DoubleTap, Hold]);
        key.down(0);
        assert_eq!(key.wait(450), Some(Hold));
        key.up(500);
        assert_eq!(key.wait(900), None);
        key.down(1000);
        key.up(1100);
        assert_eq!(key.down(1200), Some(DoubleTap));
        key.up(1300);
        key.down(2000);
        key.up(2100);
        assert_eq!(key.wait(2380), Some(Tap));
    }

    #[test]
    fn a_double_tap_alone_ignores_single_ones() {
        let mut key = Setup::new(&[DoubleTap]);
        key.down(0);
        key.up(50);
        assert_eq!(key.wait(330), None);
        key.down(1000);
        key.up(1050);
        assert_eq!(key.down(1100), Some(DoubleTap));
    }

    #[test]
    fn a_tap_that_can_grow_waits_for_the_other_keys() {
        let mut key = Setup::new(&[Tap]);
        key.uses.may_grow = true;
        // Let go early, it was meant alone.
        assert_eq!(key.down(0), None);
        assert_eq!(key.up(80), Some(Tap));
        assert_eq!(key.wait(200), None);
        // Nothing else came.
        assert_eq!(key.down(1000), None);
        assert_eq!(key.wait(1200), Some(Tap));
        assert_eq!(key.up(1300), None);
    }

    #[test]
    fn a_larger_combination_takes_over() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let (small, large) = (combo("KeyE"), combo("KeyQ+KeyE"));
        for wanted in [Tap, DoubleTap, Hold] {
            let mut gestures = Gestures::default();
            let mut uses = Uses {
                may_grow: true,
                ..Uses::default()
            };
            uses.add(wanted);
            assert_eq!(gestures.down(small, uses, at(0)).0, None);
            let tap = Uses {
                tap: true,
                ..Uses::default()
            };
            assert_eq!(gestures.down(large, tap, at(60)).0, Some(Tap));
            assert_eq!(gestures.with_key(Key::named("KeyE").unwrap()), [large]);
            assert_eq!(gestures.expire(small, at(500)), None);
            assert_eq!(gestures.up(small, at(510)), (None, None));
            assert_eq!(gestures.up(large, at(510)), (None, None));
        }
    }

    #[test]
    fn letting_go_of_several_keys_is_one_release() {
        let mut keys = Setup::new(&[Tap, DoubleTap]);
        keys.combo = combo("KeyQ+KeyE");
        keys.down(0);
        // One finger is always a little later than the other.
        assert_eq!((keys.up(80), keys.up(95)), (None, None));
        assert_eq!(keys.down(200), Some(DoubleTap));
        assert_eq!((keys.up(260), keys.up(270)), (None, None));
        keys.down(1000);
        assert_eq!((keys.up(1080), keys.up(1090)), (None, None));
        assert_eq!(keys.wait(1360), Some(Tap));
    }
}
