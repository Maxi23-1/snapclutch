//! What a recorder changed: every run with a recorder against the runs of the game alone right before and after it.

use crate::results::{Results, Slot, Usage, WINDOWS};

/// The middle of some values and how far they lie apart.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spread {
    pub middle: f64,
    pub least: f64,
    pub most: f64,
}

impl Spread {
    pub fn of(values: impl IntoIterator<Item = f64>) -> Option<Self> {
        let mut values: Vec<f64> = values
            .into_iter()
            .filter(|value| value.is_finite())
            .collect();
        values.sort_by(f64::total_cmp);
        let count = values.len();
        let (least, most) = (*values.first()?, *values.last()?);
        let middle = (values[(count - 1) / 2] + values[count / 2]) / 2.0;
        Some(Self {
            middle,
            least,
            most,
        })
    }
}

/// Changes against the game alone. Percent for rates, milliseconds for times.
#[derive(Clone, Copy, Debug, Default)]
pub struct Change {
    pub fps: f64,
    pub low_1: f64,
    pub low_01: f64,
    pub p99: f64,
    pub stutter: f64,
    pub watts: f64,
    /// Percent of one core that Windows itself used more.
    pub windows_cpu: f64,
    /// Percent of the 3D part of the graphics card that Windows itself used more.
    pub windows_card: f64,
}

fn change(slot: &Slot, alone: &[&Slot]) -> Change {
    let usual = |value: &dyn Fn(&Slot) -> f64| {
        alone.iter().map(|slot| value(slot)).sum::<f64>() / alone.len() as f64
    };
    let percent = |value: &dyn Fn(&Slot) -> f64| (value(slot) / usual(value) - 1.0) * 100.0;
    let more = |value: &dyn Fn(&Slot) -> f64| value(slot) - usual(value);
    let windows =
        |slot: &Slot, value: &dyn Fn(&Usage) -> f64| slot.usage.get(WINDOWS).map_or(0.0, value);
    Change {
        fps: percent(&|slot| slot.frames.fps),
        low_1: percent(&|slot| slot.frames.low_1),
        low_01: percent(&|slot| slot.frames.low_01),
        p99: more(&|slot| slot.frames.p99),
        stutter: more(&|slot| slot.frames.stutter),
        watts: more(&|slot| slot.card.watts),
        windows_cpu: more(&|slot| windows(slot, &|usage| usage.cpu)),
        windows_card: more(&|slot| windows(slot, &|usage| usage.engine("3D"))),
    }
}

/// The runs that count of the game alone right before and right after a run.
fn neighbours<'a>(slots: &'a [Slot], of: &Slot) -> Vec<&'a Slot> {
    let fits = |slot: &&Slot| slot.scene == of.scene && slot.recorder.is_none() && slot.counts();
    let before = slots
        .iter()
        .filter(fits)
        .rfind(|slot| slot.number < of.number);
    let after = slots
        .iter()
        .filter(fits)
        .find(|slot| slot.number > of.number);
    before.into_iter().chain(after).collect()
}

/// The runs that count of a recorder in a scene. `None` is the game alone.
pub fn runs<'a>(results: &'a Results, scene: &str, recorder: Option<&str>) -> Vec<&'a Slot> {
    let fits =
        |slot: &&Slot| slot.scene == scene && slot.recorder.as_deref() == recorder && slot.counts();
    results.slots.iter().filter(fits).collect()
}

/// One change for each run that counts.
///
/// For the game alone, each run is compared with its neighbours as if it had a recorder. Nothing was different in it,
/// so these values show how much the computer varies by itself, and what cannot be told apart from that.
pub fn changes(results: &Results, scene: &str, recorder: Option<&str>) -> Vec<Change> {
    let least = if recorder.is_none() { 2 } else { 1 };
    let compare = |slot: &Slot| {
        let alone = neighbours(&results.slots, slot);
        (alone.len() >= least).then(|| change(slot, &alone))
    };
    runs(results, scene, recorder)
        .into_iter()
        .filter_map(compare)
        .collect()
}

pub fn spread(changes: &[Change], of: impl Fn(&Change) -> f64) -> Option<Spread> {
    Spread::of(changes.iter().map(of))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::{frames::Frames, results::*};

    /// A run with one scene: alone, a, alone, b, alone.
    pub fn example() -> Results {
        let slot = |number, recorder: Option<&str>, fps: f64| Slot {
            number,
            scene: "full".into(),
            round: 1,
            recorder: recorder.map(str::to_owned),
            frames: Frames {
                fps,
                low_1: fps * 0.8,
                low_01: fps * 0.7,
                ..Frames::default()
            },
            usage: recorder
                .map(|key| {
                    let usage = Usage {
                        cpu: 7.0,
                        resident_mb: 95.0,
                        ..Usage::default()
                    };
                    (key.to_owned(), usage)
                })
                .into_iter()
                .collect(),
            ..Slot::default()
        };
        let recorder = |key: &str, name: &str| Recorder {
            key: key.into(),
            name: name.into(),
            version: "1.0".into(),
            settings: "Usual.".into(),
            manual: false,
        };
        Results {
            computer: vec![("Processor".into(), "Fast".into())],
            scenes: vec![Scene {
                key: "full".into(),
                name: "At its limit".into(),
                cap: 0.0,
                load: 100,
            }],
            recorders: vec![recorder("snapclutch", "Snapclutch"), recorder("b", "Other")],
            slots: vec![
                slot(1, None, 100.0),
                slot(2, Some("snapclutch"), 98.0),
                slot(3, None, 102.0),
                slot(4, Some("b"), 90.0),
                slot(5, None, 98.0),
            ],
            ..Results::default()
        }
    }

    #[test]
    fn neighbours_are_the_measure() {
        let results = example();
        let fps = |recorder| spread(&changes(&results, "full", recorder), |one| one.fps).unwrap();
        // Between 100 and 102.
        assert!((fps(Some("snapclutch")).middle - (98.0 / 101.0 - 1.0) * 100.0).abs() < 1e-9);
        assert!((fps(Some("b")).middle + 10.0).abs() < 1e-9);
        // Only the one in the middle has a neighbour on both sides.
        assert!((fps(None).middle - (102.0 / 99.0 - 1.0) * 100.0).abs() < 1e-9);
    }

    #[test]
    fn runs_with_problems_are_left_out() {
        let mut results = example();
        results.slots[2].problems.push("noise".into());
        let fps = changes(&results, "full", Some("snapclutch"))[0].fps;
        assert!((fps - (98.0 / 99.0 - 1.0) * 100.0).abs() < 1e-9);
        results.slots[1].problems.push("noise".into());
        assert!(changes(&results, "full", Some("snapclutch")).is_empty());
    }

    #[test]
    fn spreads() {
        let spread = Spread::of([3.0, 1.0, 2.0, 10.0]).unwrap();
        assert_eq!((spread.middle, spread.least, spread.most), (2.5, 1.0, 10.0));
        assert_eq!(Spread::of([f64::NAN]), None);
    }
}
