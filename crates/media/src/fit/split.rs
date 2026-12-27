//! Where a clip is cut into parts that each fit.

/// Seconds between two values of the loudness.
pub const STEP: f64 = 0.05;

/// What is known about the moments of a clip.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Moments {
    /// Loudness, one value for every [`STEP`]. Empty if there is no sound.
    pub loudness: Vec<f32>,
    /// Seconds where a new scene starts.
    pub scenes: Vec<f64>,
}

/// Cuts `duration` into parts that are at most `longest` seconds, near equal, and starts them at quiet moments
/// or new scenes. Gives the time of every cut, without the start and the end.
pub fn cuts(duration: f64, longest: f64, moments: &Moments) -> Vec<f64> {
    if duration <= longest || longest <= 0.0 {
        return Vec::new();
    }
    // A little room, so that the cuts can move.
    let parts = (duration / longest * 1.04).ceil().max(2.0) as usize;
    let mut cuts = Vec::new();
    let mut start = 0.0;
    for part in 1..parts {
        let left = (parts - part) as f64;
        // This part must not be too long, and what remains must fit into the parts that remain.
        let latest = (start + longest).min(duration);
        let earliest = (duration - left * longest).max(start);
        // What was lost or won before is shared by all parts that are left.
        let ideal = (start + (duration - start) / (left + 1.0)).clamp(earliest, latest);
        let reach = (longest * 0.2).min(5.0);
        let at = quietest(
            ideal,
            (ideal - reach).max(earliest),
            (ideal + reach).min(latest),
            moments,
        );
        cuts.push(at);
        start = at;
    }
    cuts
}

fn quietest(ideal: f64, from: f64, to: f64, moments: &Moments) -> f64 {
    let reach = (to - from).max(0.01);
    let index = |at: f64| (at / STEP) as usize;
    let all = &moments.loudness;
    let range = index(from).min(all.len())..index(to).min(all.len());
    let loudest = all[range].iter().copied().fold(1e-6, f32::max);
    let cost = |at: f64| {
        let far = (at - ideal).abs() / reach;
        // One value could be a gap between two sounds. A pause has several.
        let near = index(at).saturating_sub(2)..(index(at) + 3).min(all.len());
        let count = near.len();
        let noise = match count {
            0 => 0.0,
            _ => f64::from(all[near].iter().sum::<f32>() / loudest) / count as f64,
        };
        let scene = moments
            .scenes
            .iter()
            .any(|scene| (scene - at).abs() < 0.001);
        0.5 * far + noise - if scene { 0.6 } else { 0.0 }
    };
    let steps = ((to - from) / STEP) as usize;
    (0..=steps)
        .map(|step| from + step as f64 * STEP)
        .chain(
            moments
                .scenes
                .iter()
                .copied()
                .filter(|scene| (from..=to).contains(scene)),
        )
        .chain([ideal])
        .min_by(|a, b| cost(*a).total_cmp(&cost(*b)))
        .unwrap_or(ideal)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(duration: f64, cuts: &[f64]) -> Vec<f64> {
        let mut edges = vec![0.0];
        edges.extend(cuts);
        edges.push(duration);
        edges.windows(2).map(|pair| pair[1] - pair[0]).collect()
    }

    #[test]
    fn no_part_is_ever_too_long() {
        for duration in [0.3, 10.0, 61.0, 600.0, 7201.0] {
            for longest in [0.2, 7.0, 30.0, 59.9] {
                // A trap: the quiet moments are all in inconvenient places.
                let loudness = (0..(duration / STEP) as usize)
                    .map(|at| if at % 97 < 5 { 0.0 } else { 1.0 })
                    .collect();
                let moments = Moments {
                    loudness,
                    scenes: vec![duration * 0.41, duration * 0.77],
                };
                let cuts = cuts(duration, longest, &moments);
                for part in parts(duration, &cuts) {
                    assert!(part > 0.0 && part <= longest + 1e-6, "{part} of {longest}");
                }
                assert!(cuts.len() as f64 <= (duration / longest * 1.04).ceil());
            }
        }
    }

    #[test]
    fn a_pause_is_better_than_the_middle_of_a_word() {
        let mut loudness = vec![0.5; 1200];
        loudness[620..640].fill(0.0);
        let moments = Moments {
            loudness,
            scenes: Vec::new(),
        };
        let cut = cuts(60.0, 33.0, &moments)[0];
        assert!((31.0..32.0).contains(&cut), "{cut}");
    }

    #[test]
    fn a_new_scene_attracts() {
        let moments = Moments {
            loudness: Vec::new(),
            scenes: vec![28.4],
        };
        assert_eq!(cuts(60.0, 34.0, &moments), [28.4]);
        assert_eq!(cuts(60.0, 34.0, &Moments::default()), [30.0]);
        assert!(cuts(20.0, 34.0, &moments).is_empty());
    }
}
