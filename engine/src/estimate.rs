//! What clips weigh, for the interface.

use std::time::Duration;

use crate::{
    capture::{Format, Limits},
    encoders::Codec,
};

/// Shorter buffers say little about a whole clip.
const ENOUGH: Duration = Duration::from_secs(30);

/// Bytes per second. The cautious guess holds until something was measured.
pub struct Estimator {
    guess: f64,
    average: Option<f64>,
    /// The highest average since the format was chosen: a quiet desktop says nothing about games.
    busiest: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Estimates {
    /// False while it is only a guess.
    pub measured: bool,
    /// Memory for the chosen length, in busy scenes.
    pub memory_bytes: u64,
    /// The longest clip that the memory limit allows, in busy scenes.
    pub longest_clip: Duration,
    pub clip_bytes: u64,
}

impl Estimator {
    pub fn new(codec: Codec, format: Format) -> Self {
        Self { guess: cautious_rate(codec, format), average: None, busiest: 0.0 }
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

    pub fn estimates(&self, limits: Limits) -> Estimates {
        // A quarter of the guess is the least that a game may need.
        let busy = self.average.map_or(self.guess, |_| self.busiest.max(self.guess / 4.0));
        let clip = |rate: f64| ((rate * limits.length.as_secs_f64()) as u64).min(limits.bytes);
        Estimates {
            measured: self.average.is_some(),
            memory_bytes: clip(busy),
            longest_clip: Duration::from_secs((limits.bytes as f64 / busy) as u64),
            clip_bytes: clip(self.average.unwrap_or(self.guess)),
        }
    }
}

/// On the high side for a busy game at Rollback's quality. Not measured yet: RESULTS.md will tell.
fn cautious_rate(codec: Codec, format: Format) -> f64 {
    let bits_per_pixel = match codec {
        Codec::Av1 => 0.20,
        Codec::Hevc => 0.28,
        Codec::H264 => 0.35,
    };
    let pixels = f64::from(format.width) * f64::from(format.height);
    // Twice as many frames do not weigh twice as much: they look more alike.
    let frames = 60.0 * (format.rate.per_second() / 60.0).powf(0.75);
    pixels * frames * bits_per_pixel / 8.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rate::Rate;

    const LIMITS: Limits = Limits { length: Duration::from_secs(300), bytes: 1_000_000_000 };

    fn estimator() -> Estimator {
        let rate = Rate { frames: 60, seconds: 1 };
        Estimator::new(Codec::Av1, Format { width: 1920, height: 1080, rate })
    }

    #[test]
    fn a_guess_comes_before_any_measure() {
        let mut estimator = estimator();
        estimator.measure((Duration::from_secs(5), 10), LIMITS);
        let estimates = estimator.estimates(LIMITS);
        // 1080p at 60 frames per second in AV1: 25 Mbit/s.
        assert_eq!((estimates.measured, estimates.clip_bytes), (false, 933_120_000));
        assert_eq!(estimates.longest_clip, Duration::from_secs(321));
    }

    #[test]
    fn measures_replace_the_guess() {
        let mut estimator = estimator();
        estimator.measure((Duration::from_secs(100), 200_000_000), LIMITS);
        estimator.measure((Duration::from_secs(100), 100_000_000), LIMITS);
        let estimates = estimator.estimates(LIMITS);
        assert_eq!((estimates.measured, estimates.clip_bytes), (true, 300_000_000));
        // The busy scene still counts.
        assert_eq!((estimates.memory_bytes, estimates.longest_clip), (600_000_000, Duration::from_secs(500)));
    }

    #[test]
    fn a_clip_never_exceeds_the_memory() {
        let mut estimator = estimator();
        estimator.measure((Duration::from_secs(100), 900_000_000), LIMITS);
        let estimates = estimator.estimates(LIMITS);
        assert_eq!((estimates.memory_bytes, estimates.clip_bytes), (LIMITS.bytes, LIMITS.bytes));
        assert_eq!(estimates.longest_clip, Duration::from_secs(111));
    }
}
