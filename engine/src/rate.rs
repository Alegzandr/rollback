//! Frame rates.

use std::fmt;

/// What a CPU may encode next to a game. Screens at 75 Hz keep their rate.
pub const CPU_MAX: f64 = 75.0;

/// Below this, a clip is not worth lowering further.
const MIN: f64 = 30.0;

/// Frames per second, as a fraction: a third of 100 is not a whole number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rate {
    pub frames: u32,
    pub seconds: u32,
}

impl Rate {
    /// The rate asked for, or the screen's if it is lower. Each step of `lowered` divides it more.
    pub fn choose(asked: u32, refresh_hz: u32, lowered: u32) -> Self {
        Self { frames: asked.min(nominal(refresh_hz.max(1))), seconds: 1 + lowered }.simplified()
    }

    pub fn per_second(self) -> f64 {
        f64::from(self.frames) / f64::from(self.seconds)
    }

    pub fn can_be_lowered(self) -> bool {
        self.per_second() / 2.0 >= MIN
    }

    fn simplified(self) -> Self {
        if self.frames.is_multiple_of(self.seconds) {
            Self { frames: self.frames / self.seconds, seconds: 1 }
        } else {
            self
        }
    }
}

impl fmt::Display for Rate {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", (self.per_second() * 100.0).round() / 100.0)
    }
}

/// Windows rounds down: it says 59 Hz for a screen at 59.94, 143 for 143.98 and so on.
pub fn nominal(refresh_hz: u32) -> u32 {
    const ROUNDED_DOWN: [u32; 10] = [23, 29, 59, 74, 99, 119, 143, 164, 239, 359];
    if ROUNDED_DOWN.contains(&refresh_hz) { refresh_hz + 1 } else { refresh_hz }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rate_asked_for_stops_at_the_screen() {
        for (asked, refresh_hz, expected) in
            [(60, 480, "60"), (60, 144, "60"), (60, 59, "60"), (60, 50, "50"), (120, 144, "120"), (240, 143, "144")]
        {
            assert_eq!(Rate::choose(asked, refresh_hz, 0).to_string(), expected, "{asked} at {refresh_hz} Hz");
        }
    }

    #[test]
    fn a_slow_encoder_gets_fewer_frames() {
        assert_eq!(Rate::choose(120, 480, 1).to_string(), "60");
        assert_eq!(Rate::choose(100, 480, 2).to_string(), "33.33");
        assert!(Rate::choose(60, 60, 0).can_be_lowered());
        assert!(!Rate::choose(60, 60, 1).can_be_lowered());
    }
}
