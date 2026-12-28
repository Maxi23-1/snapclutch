//! What the times of frames say about how a game felt.

use serde::{Deserialize, Serialize};

/// Times are in milliseconds.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Frames {
    pub count: usize,
    pub fps: f64,
    /// Frames per second, if all frames were as slow as the slowest 1% on average.
    pub low_1: f64,
    /// The same for the slowest 0.1%.
    pub low_01: f64,
    pub median: f64,
    /// 99 of 100 frames were at least as quick.
    pub p99: f64,
    pub longest: f64,
    /// Standard deviation of all frame times.
    pub deviation: f64,
    /// Mean difference between a frame and the one before it. This is what stutter feels like: a rate that
    /// drifts slowly has a deviation too, but nobody sees it.
    pub stutter: f64,
    /// Frames that took more than twice the median.
    pub hitches: usize,
}

/// `moments` are the times at which frames were shown, in seconds.
pub fn judge(moments: &[f64]) -> Frames {
    let gaps: Vec<f64> = moments
        .windows(2)
        .map(|pair| (pair[1] - pair[0]) * 1000.0)
        .collect();
    if gaps.is_empty() {
        return Frames::default();
    }
    let mean = |values: &[f64]| values.iter().sum::<f64>() / values.len().max(1) as f64;
    let mut sorted = gaps.clone();
    sorted.sort_by(f64::total_cmp);
    let count = sorted.len();
    let slowest = |share: f64| {
        let many = ((count as f64 * share).ceil() as usize).clamp(1, count);
        1000.0 / mean(&sorted[count - many..])
    };
    let average = mean(&gaps);
    let squares: Vec<f64> = gaps.iter().map(|gap| (gap - average).powi(2)).collect();
    let steps: Vec<f64> = gaps
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .collect();
    let median = sorted[count / 2];
    Frames {
        count,
        fps: 1000.0 / average,
        low_1: slowest(0.01),
        low_01: slowest(0.001),
        median,
        p99: sorted[((count as f64 * 0.99).ceil() as usize).clamp(1, count) - 1],
        longest: sorted[count - 1],
        deviation: mean(&squares).sqrt(),
        stutter: mean(&steps),
        hitches: gaps.iter().filter(|gap| **gap > median * 2.0).count(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moments(gaps: impl IntoIterator<Item = f64>) -> Vec<f64> {
        let mut now = 5.0;
        let mut all = vec![now];
        for gap in gaps {
            now += gap / 1000.0;
            all.push(now);
        }
        all
    }

    fn near(one: f64, other: f64) {
        assert!((one - other).abs() < 1e-6, "{one} is not {other}");
    }

    #[test]
    fn even_frames_have_no_stutter() {
        let frames = judge(&moments(vec![10.0; 1000]));
        near(frames.fps, 100.0);
        near(frames.low_1, 100.0);
        near(frames.stutter, 0.0);
        assert_eq!(frames.hitches, 0);
    }

    #[test]
    fn slow_frames_show_in_the_lows() {
        // 10 of 1000 take 30 ms, one of them 50 ms.
        let gap = |index: usize| match index {
            500 => 50.0,
            index if index % 100 == 7 && index != 507 => 30.0,
            _ => 10.0,
        };
        let frames = judge(&moments((0..1000).map(gap)));
        near(frames.low_1, 1000.0 / 32.0);
        near(frames.low_01, 20.0);
        near(frames.longest, 50.0);
        near(frames.median, 10.0);
        near(frames.p99, 10.0);
        assert_eq!(frames.hitches, 10);
    }

    #[test]
    fn slow_drift_is_not_stutter() {
        let drift = judge(&moments((0..1000).map(|index| 10.0 + index as f64 / 100.0)));
        let jumps = judge(&moments((0..1000).map(|index| [10.0, 20.0][index % 2])));
        assert!(drift.deviation > 2.0 && drift.stutter < 0.02);
        near(jumps.stutter, 10.0);
    }

    #[test]
    fn nothing_is_not_an_error() {
        assert_eq!(judge(&[]), Frames::default());
        assert_eq!(judge(&[1.0]), Frames::default());
    }
}
