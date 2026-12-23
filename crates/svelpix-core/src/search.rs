//! Search for the lowest quality that passes, guided by the scores seen.
//!
//! Each trial encodes, decodes and scores the whole image, so trials are what
//! a conversion spends its time on. Scores rise steadily with quality, so they
//! tell roughly how far away the answer is. The estimate only orders the
//! search: the result is still a quality that passed, next to one that failed
//! (or the lowest allowed).
//!
//! The constants were chosen on recorded curves of four photos in JPEG, WebP,
//! AVIF and JPEG XL at six targets, where the search took 31% fewer trials
//! than a bisection.

use crate::regions::REGION_MARGIN;

/// Quality lost per point of score margin, assumed until two scores are known.
const QUALITY_PER_POINT: f64 = 3.0;
/// Score points per quality step considered plausible. Neighbouring encodes
/// differ by noise as much as by quality, which gives useless slopes.
const SLOPE: std::ops::RangeInclusive<f64> = 0.2..=1.0;
/// Trials allowed beyond a bisection's when the estimates turn out badly.
const EXTRA_TRIALS: u32 = 2;

/// How far a candidate is above (positive) or below the global and regional
/// gates. `worst` is the worst region's score, if regions were scored.
pub(crate) fn margin(score: f64, worst: Option<f64>, threshold: f64) -> f64 {
    let global = score - threshold;
    worst.map_or(global, |worst| {
        global.min(worst - (threshold - REGION_MARGIN))
    })
}

/// Picks the qualities to try in `low..=high`: the highest first, because
/// nothing passes if it fails, then towards the lowest that passes. Takes at
/// most [`EXTRA_TRIALS`] more than a bisection would.
#[derive(Debug)]
pub(crate) struct QualitySearch {
    /// Inclusive bounds of the qualities still undecided.
    low: i32,
    high: i32,
    /// Trials left. `high - low + 1` never exceeds `2^left - 1`, so plain
    /// bisection can always finish within them.
    left: u32,
    started: bool,
    /// The trial with the margin closest to zero.
    closest: Option<Point>,
    /// The lowest pass so far and the pass before it.
    passes: [Option<Point>; 2],
    /// The highest failure so far.
    failure: Option<Point>,
}

/// A quality and its margin.
type Point = (i32, f64);

/// Score points per quality step between two trials, kept plausible.
fn slope((q0, m0): Point, (q1, m1): Point) -> f64 {
    ((m1 - m0) / f64::from(q1 - q0)).clamp(*SLOPE.start(), *SLOPE.end())
}

impl QualitySearch {
    pub(crate) fn new(low: u8, high: u8) -> Self {
        Self {
            low: i32::from(low),
            high: i32::from(high),
            left: 0,
            started: false,
            closest: None,
            passes: [None; 2],
            failure: None,
        }
    }

    /// The next quality to try, or `None` when the search is over.
    pub(crate) fn next(&self) -> Option<u8> {
        if self.low > self.high {
            return None;
        }
        let quality = if self.started {
            // Whatever the result, what remains must fit in the trials left.
            let side = (1 << (self.left - 1)) - 1;
            self.guess()
                .clamp(self.high - side, self.low + side)
                .clamp(self.low, self.high)
        } else {
            self.high
        };
        u8::try_from(quality).ok()
    }

    /// Record a trial of the quality [`Self::next`] returned. `margin` is how
    /// far its score is above the target; `passed` also covers other gates.
    pub(crate) fn record(&mut self, quality: u8, margin: f64, passed: bool) {
        let quality = i32::from(quality);
        if passed {
            self.high = quality - 1;
        } else {
            self.low = quality + 1;
        }
        if !self.started {
            self.started = true;
            // A bisection of n qualities takes at most bits(n) trials.
            let undecided = (self.high - self.low + 1).max(0).unsigned_abs();
            self.left = u32::BITS - undecided.leading_zeros() + EXTRA_TRIALS;
        } else {
            self.left = self.left.saturating_sub(1).max(1);
        }
        // A candidate can fail for another reason than its score, which then
        // says nothing about where the passing qualities start.
        if margin.is_finite() && passed == (margin >= 0.0) {
            let point = (quality, margin);
            if self.closest.is_none_or(|(_, m)| margin.abs() < m.abs()) {
                self.closest = Some(point);
            }
            if passed {
                self.passes = [Some(point), self.passes[0]];
            } else {
                self.failure = Some(point);
            }
        }
    }

    /// Estimated lowest passing quality, or the middle if scores do not tell.
    fn guess(&self) -> i32 {
        let estimate = match (self.passes, self.failure, self.closest) {
            ([Some(pass), _], Some(failure), Some((quality, margin))) => {
                f64::from(quality) - margin / slope(pass, failure)
            }
            // Nothing has failed yet: go one step further to find a failure.
            ([Some(pass), Some(before)], None, _) => {
                f64::from(pass.0) - pass.1 / slope(pass, before) - 1.0
            }
            ([Some(pass), None], None, _) => f64::from(pass.0) - pass.1 * QUALITY_PER_POINT,
            _ => return self.low + (self.high - self.low) / 2,
        };
        // Saturating cast; `next` clamps it to the undecided range.
        estimate.ceil() as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs a search over `score(quality)`; returns the lowest quality that
    /// passed and the number of trials.
    fn run(range: (u8, u8), target: f64, score: impl Fn(u8) -> f64) -> (Option<u8>, usize) {
        let mut search = QualitySearch::new(range.0, range.1);
        let (mut best, mut trials) = (None, 0);
        while let Some(quality) = search.next() {
            trials += 1;
            let margin = score(quality) - target;
            search.record(quality, margin, margin >= 0.0);
            if margin >= 0.0 {
                best = Some(quality);
            }
        }
        (best, trials)
    }

    fn lowest(range: (u8, u8), target: f64, score: impl Fn(u8) -> f64) -> Option<u8> {
        (range.0..=range.1).find(|&q| score(q) >= target)
    }

    /// Finds the exact boundary on every monotonic curve, whatever its shape,
    /// within the promised number of trials.
    #[test]
    fn finds_the_lowest_passing_quality() {
        type Curve = fn(f64) -> f64;
        let curves: [Curve; 6] = [
            |q| q,
            |q| 60.0 + q * 0.38,
            |q| 100.0 * (q / 100.0).sqrt(),
            |q| 100.0 * (q / 100.0).powi(6),
            |q| if q < 70.0 { 10.0 } else { 95.0 },
            |q| 98.0 - (100.0 - q).powf(1.4) * 0.2,
        ];
        for (i, curve) in curves.iter().enumerate() {
            for range in [(1u8, 100u8), (40, 95), (60, 60), (60, 61), (7, 9)] {
                let score = |q: u8| curve(f64::from(q));
                let bisection = 1 + u32::BITS - u32::from(range.1 - range.0).leading_zeros();
                for target in 1..=100 {
                    let target = f64::from(target);
                    let (best, trials) = run(range, target, score);
                    assert_eq!(
                        best,
                        lowest(range, target, score),
                        "curve {i} {range:?} target {target}"
                    );
                    assert!(
                        trials <= (bisection + EXTRA_TRIALS) as usize,
                        "curve {i} {range:?} target {target}: {trials} trials"
                    );
                }
            }
        }
    }

    #[test]
    fn smooth_curves_take_fewer_trials_than_bisection() {
        let (mut total, mut searches) = (0, 0);
        for exponent in [0.8, 1.0, 1.2] {
            let score = |q: u8| 98.0 - (100.0 - f64::from(q)).powf(exponent) * 0.4;
            for target in [90.0, 85.0, 80.0] {
                total += run((1, 100), target, score).1;
                searches += 1;
            }
        }
        // A bisection takes 7 or 8 trials here.
        assert!(
            total < searches * 7,
            "{total} trials in {searches} searches"
        );
    }

    #[test]
    fn stops_when_the_highest_quality_fails() {
        assert_eq!(run((1, 100), 90.0, |_| 89.9), (None, 1));
        assert_eq!(run((50, 50), 10.0, |_| 20.0), (Some(50), 1));
    }

    /// A gate other than the score (alpha, for example) must not mislead or
    /// stall the search.
    #[test]
    fn failures_unrelated_to_the_score_still_converge() {
        let mut search = QualitySearch::new(1, 100);
        let mut trials = 0;
        let mut best = None;
        while let Some(quality) = search.next() {
            trials += 1;
            let passed = quality >= 77;
            search.record(quality, 8.0, passed);
            best = if passed { Some(quality) } else { best };
        }
        assert_eq!(best, Some(77));
        assert!(trials <= 10);
    }

    #[test]
    fn margin_is_the_tighter_gate() {
        assert_eq!(margin(92.0, None, 90.0), 2.0);
        assert_eq!(margin(92.0, Some(81.0), 90.0), 1.0);
        assert_eq!(margin(92.0, Some(79.0), 90.0), -1.0);
    }
}
