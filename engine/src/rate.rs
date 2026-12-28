//! Frame rates, and the automatic choice.

use std::fmt;

/// Smoother than most players and sites show, for a reasonable size.
const AUTO_MAX: u32 = 120;

/// What a CPU may encode next to a game. Screens at 75 Hz keep their rate.
pub const CPU_MAX: f64 = 75.0;

/// Below this, a clip is not worth lowering further.
const MIN: f64 = 30.0;

/// Frames per second, as a fraction: a third of 280 Hz is not a whole number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rate {
    pub frames: u32,
    pub seconds: u32,
}

impl Rate {
    /// Every nth picture of the screen, so that motion stays regular: the most that does not
    /// exceed 120, or the rate asked for. Each step of `lowered` goes to the next divisor.
    pub fn choose(asked: Option<u32>, refresh_hz: u32, lowered: u32) -> Self {
        let screen = nominal(refresh_hz.max(1));
        let (frames, divisor) = match asked {
            Some(asked) => (asked.min(screen), 1),
            None => (screen, screen.div_ceil(AUTO_MAX)),
        };
        Self { frames, seconds: divisor + lowered }.simplified()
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

    fn auto(refresh_hz: u32) -> String {
        Rate::choose(None, refresh_hz, 0).to_string()
    }

    #[test]
    fn the_automatic_rate_divides_the_screen() {
        for (refresh_hz, expected) in
            [(60, "60"), (59, "60"), (75, "75"), (120, "120"), (144, "72"), (143, "72"), (240, "120"), (480, "120")]
        {
            assert_eq!(auto(refresh_hz), expected, "{refresh_hz} Hz");
        }
        assert_eq!((auto(165), auto(280)), ("82.5".into(), "93.33".into()));
    }

    #[test]
    fn the_rate_asked_for_stops_at_the_screen() {
        let asked = |fps, refresh_hz| Rate::choose(Some(fps), refresh_hz, 0).to_string();
        assert_eq!((asked(120, 144), asked(240, 144)), ("120".into(), "144".into()));
    }

    #[test]
    fn a_slow_encoder_gets_fewer_frames() {
        assert_eq!(Rate::choose(None, 480, 1).to_string(), "96");
        assert_eq!(Rate::choose(Some(120), 480, 1).to_string(), "60");
        assert!(Rate::choose(None, 60, 0).can_be_lowered());
        assert!(!Rate::choose(None, 60, 1).can_be_lowered());
    }
}
