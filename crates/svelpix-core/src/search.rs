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
//! than a bisection. Those of [`Start::jpeg`] come from 40 JPEG images, 24 of
//! them photos, at four targets; those of [`Start::avif`] and [`Start::jxl`]
//! are the median answers for 13 photos, each cropped and scaled down.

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

/// Where a search starts when the answer can be estimated.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Start {
    quality: u8,
    /// Quality to go down per point of margin after a first trial that passes.
    down: f64,
    /// Quality to go up per missing point after a first trial that fails.
    up: f64,
}

impl Start {
    /// JPEG gains more score per step near the top, so it goes up less.
    pub(crate) fn jpeg(quality: u8) -> Self {
        Self {
            quality,
            down: 2.0,
            up: 0.75,
        }
    }

    /// The usual AVIF answer for a score of `target`.
    pub(crate) fn avif(target: f64) -> Self {
        Self::expected(target, [51.0, 61.0, 80.0])
    }

    /// The usual JPEG XL answer for a score of `target`.
    pub(crate) fn jxl(target: f64) -> Self {
        Self::expected(target, [60.0, 75.0, 88.0])
    }

    /// Interpolates the usual answers for scores of 80, 85 and 90. Many images
    /// cannot reach 95, which the highest quality shows in one trial.
    fn expected(target: f64, [q80, q85, q90]: [f64; 3]) -> Self {
        let (from, to, base) = match target {
            t if t < 85.0 => (q80, q85, 80.0),
            t if t < 90.0 => (q85, q90, 85.0),
            _ => (q90, 100.0, 90.0),
        };
        let quality = from + (to - from) * (target - base) / 5.0;
        Self {
            quality: quality.round().clamp(1.0, 100.0) as u8,
            down: QUALITY_PER_POINT,
            up: QUALITY_PER_POINT,
        }
    }
}

/// Picks the qualities to try in `low..=high`: first the highest, because
/// nothing passes if it fails, or a given start, then towards the lowest that
/// passes. After the first trial it takes at most [`EXTRA_TRIALS`] more than a
/// bisection of what is left would.
#[derive(Debug)]
pub(crate) struct QualitySearch {
    /// Inclusive bounds of the qualities still undecided.
    low: i32,
    high: i32,
    /// The first quality to try.
    first: i32,
    /// Quality lost per point of margin, until two scores are known, and
    /// gained per missing point.
    down: f64,
    up: f64,
    /// Trials left. `high - low + 1` never exceeds `2^left - 1`, so plain
    /// bisection can always finish within them.
    left: u32,
    started: bool,
    /// The trial with the margin closest to zero.
    closest: Option<Point>,
    /// The lowest pass so far and the pass before it.
    passes: [Option<Point>; 2],
    /// The highest failure so far and the failure before it.
    failures: [Option<Point>; 2],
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
            first: i32::from(high),
            down: QUALITY_PER_POINT,
            up: QUALITY_PER_POINT,
            left: 0,
            started: false,
            closest: None,
            passes: [None; 2],
            failures: [None; 2],
        }
    }

    /// Starts at `start` instead of `high`. When nothing passes, `high` is
    /// still the last quality tried.
    pub(crate) fn starting_at(low: u8, high: u8, start: Start) -> Self {
        let mut search = Self::new(low, high);
        search.first = i32::from(start.quality).min(search.high).max(search.low);
        search.down = start.down;
        search.up = start.up;
        search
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
            self.first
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
                self.failures = [Some(point), self.failures[0]];
            }
        }
    }

    /// Estimated lowest passing quality, or the middle if scores do not tell.
    fn guess(&self) -> i32 {
        let estimate = match (self.passes, self.failures, self.closest) {
            ([Some(pass), _], [Some(failure), _], Some((quality, margin))) => {
                f64::from(quality) - margin / slope(pass, failure)
            }
            // Nothing has failed yet: go one step further to find a failure.
            ([Some(pass), Some(before)], [None, _], _) => {
                f64::from(pass.0) - pass.1 / slope(pass, before) - 1.0
            }
            ([Some(pass), None], [None, _], _) => f64::from(pass.0) - pass.1 * self.down,
            // Nothing has passed yet: go one step further to find a pass.
            ([None, _], [Some(failure), Some(before)], _) => {
                f64::from(failure.0) - failure.1 / slope(before, failure) + 1.0
            }
            ([None, _], [Some(failure), None], _) => f64::from(failure.0) - failure.1 * self.up,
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
        drive(QualitySearch::new(range.0, range.1), target, score)
    }

    fn drive(
        mut search: QualitySearch,
        target: f64,
        score: impl Fn(u8) -> f64,
    ) -> (Option<u8>, usize) {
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

    /// Starting anywhere still finds the exact boundary, on either side, and
    /// reports that nothing passes.
    #[test]
    fn any_start_finds_the_lowest_passing_quality() {
        let curves: [fn(f64) -> f64; 4] = [
            |q| 60.0 + q * 0.38,
            |q| 98.0 - (100.0 - q).powf(1.4) * 0.2,
            |q| if q < 70.0 { 10.0 } else { 95.0 },
            |q| 100.0 * (q / 100.0).powi(6),
        ];
        for (i, curve) in curves.iter().enumerate() {
            let score = |q: u8| curve(f64::from(q));
            for first in [1, 40, 41, 80, 97, 98, 255] {
                for target in 1..=100 {
                    let target = f64::from(target);
                    let search = QualitySearch::starting_at(40, 98, Start::jpeg(first));
                    let (best, trials) = drive(search, target, score);
                    assert_eq!(
                        best,
                        lowest((40, 98), target, score),
                        "curve {i} first {first} target {target}"
                    );
                    // The start, then a bisection of at most 58 qualities.
                    assert!(trials <= 1 + 6 + EXTRA_TRIALS as usize);
                }
            }
        }
    }

    #[test]
    fn an_unreachable_target_ends_at_the_highest_quality() {
        for target in [50.0, 80.0, 90.0, 95.0, 100.0] {
            for start in [Start::avif(target), Start::jxl(target)] {
                let mut search = QualitySearch::starting_at(1, 100, start);
                let mut last = None;
                while let Some(quality) = search.next() {
                    search.record(quality, -0.1, false);
                    last = Some(quality);
                }
                assert_eq!(last, Some(100), "target {target}");
            }
        }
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
