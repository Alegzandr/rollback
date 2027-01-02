//! What clips weigh, for the interface.

use std::time::Duration;

use crate::capture::{Format, Limits};

/// Shorter buffers say little about a whole clip.
const ENOUGH: Duration = Duration::from_secs(30);

/// Bytes per second. The cautious guess holds until something was measured.
pub struct Estimator {
    guess: f64,
    average: Option<f64>,
    /// The highest average so far: a quiet desktop says nothing about games.
    busiest: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Estimates {
    /// False while it is only a guess.
    pub measured: bool,
    /// Memory for the chosen length, or room on the disk, in busy scenes.
    pub memory_bytes: u64,
    /// The longest clip that the limit allows, in busy scenes.
    pub longest_clip: Duration,
    pub clip_bytes: u64,
    /// Bytes per second, on average and in busy scenes.
    pub clip_rate: u64,
    pub busy_rate: u64,
}

impl Estimator {
    pub fn new(format: Format) -> Self {
        Self { guess: cautious_rate(format), average: None, busiest: 0.0 }
    }

    /// What was learned in the old format still says more about the new one than a guess.
    pub fn follow(&mut self, format: Format) {
        let scale = self.scale(format);
        self.average = self.average.map(|rate| rate * scale);
        self.busiest *= scale;
        self.guess = cautious_rate(format);
    }

    fn scale(&self, format: Format) -> f64 {
        cautious_rate(format) / self.guess
    }

    /// Takes the length and the size of the buffer.
    pub fn measure(&mut self, (length, bytes): (Duration, u64), limits: Limits) {
        if length < ENOUGH.min(limits.length / 2) {
            return;
        }
        let rate = bytes as f64 / length.as_secs_f64();
        self.average = Some(rate);
        self.busiest = self.busiest.max(rate);
    }

    /// For a format that may not be in use yet.
    pub fn estimates(&self, format: Format, limits: Limits) -> Estimates {
        let scale = self.scale(format);
        // A quarter of the guess is the least that a game may need.
        let busy = self.average.map_or(self.guess, |_| self.busiest.max(self.guess / 4.0)) * scale;
        let average = self.average.unwrap_or(self.guess) * scale;
        let clip = |rate: f64| ((rate * limits.length.as_secs_f64()) as u64).min(limits.bytes);
        Estimates {
            measured: self.average.is_some(),
            memory_bytes: clip(busy),
            longest_clip: Duration::from_secs((limits.bytes as f64 / busy) as u64),
            clip_bytes: clip(average),
            clip_rate: average as u64,
            busy_rate: busy as u64,
        }
    }
}

/// Between the calm and the busy games that were measured, 30 to 150 Mbit/s in 1080p at 60 frames per
/// second. At this quality, the codec hardly changes the weight.
/// `ui/src/renderer/reach.ts` holds the same one.
fn cautious_rate(format: Format) -> f64 {
    const BITS_PER_PIXEL: f64 = 0.4;
    let pixels = f64::from(format.width) * f64::from(format.height);
    // Twice as many frames do not weigh twice as much: they look more alike.
    let frames = 60.0 * (format.rate.per_second() / 60.0).powf(0.75);
    pixels * frames * BITS_PER_PIXEL / 8.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rate::Rate;

    const LIMITS: Limits = Limits { length: Duration::from_secs(300), bytes: 1_000_000_000, on_disk: false };

    const FORMAT: Format = Format { width: 1920, height: 1080, rate: Rate { frames: 60, seconds: 1 } };

    fn estimator() -> Estimator {
        Estimator::new(FORMAT)
    }

    #[test]
    fn another_format_scales_what_was_measured() {
        let mut estimator = estimator();
        estimator.measure((Duration::from_secs(100), 200_000_000), LIMITS);
        let larger = Format { width: 3840, height: 2160, ..FORMAT };
        let asked = estimator.estimates(larger, LIMITS);
        assert_eq!((asked.measured, asked.clip_rate, asked.busy_rate), (true, 8_000_000, 8_000_000));
        // The same once it is in use, and back to the first value after it.
        estimator.follow(larger);
        assert_eq!(estimator.estimates(larger, LIMITS), asked);
        assert_eq!(estimator.estimates(FORMAT, LIMITS).clip_rate, 2_000_000);
    }

    #[test]
    fn a_guess_comes_before_any_measure() {
        let mut estimator = estimator();
        estimator.measure((Duration::from_secs(5), 10), LIMITS);
        let estimates = estimator.estimates(FORMAT, Limits { bytes: 2_000_000_000, ..LIMITS });
        // 1080p at 60 frames per second: 50 Mbit/s.
        assert_eq!((estimates.measured, estimates.clip_bytes), (false, 1_866_240_000));
        assert_eq!(estimates.longest_clip, Duration::from_secs(321));
    }

    #[test]
    fn measures_replace_the_guess() {
        let mut estimator = estimator();
        estimator.measure((Duration::from_secs(100), 200_000_000), LIMITS);
        estimator.measure((Duration::from_secs(100), 100_000_000), LIMITS);
        let estimates = estimator.estimates(FORMAT, LIMITS);
        assert_eq!((estimates.measured, estimates.clip_bytes), (true, 300_000_000));
        // The busy scene still counts.
        assert_eq!((estimates.memory_bytes, estimates.longest_clip), (600_000_000, Duration::from_secs(500)));
    }

    #[test]
    fn a_clip_never_exceeds_the_memory() {
        let mut estimator = estimator();
        estimator.measure((Duration::from_secs(100), 900_000_000), LIMITS);
        let estimates = estimator.estimates(FORMAT, LIMITS);
        assert_eq!((estimates.memory_bytes, estimates.clip_bytes), (LIMITS.bytes, LIMITS.bytes));
        assert_eq!(estimates.longest_clip, Duration::from_secs(111));
    }
}
