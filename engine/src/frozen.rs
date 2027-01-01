//! Tells a dead screen capture from a game that stands still.
//!
//! A game in exclusive fullscreen usually leaves the screen capture empty, which `exclusive.rs` sees.
//! But Windows may also give it one picture and then nothing more, without a word: every clip would
//! show that picture. The capture is asked for again each time the picture stands still for long. One
//! that works gives the same picture, as nothing moved. A dead one gives another picture, which then
//! stands still too: the game did move, and the capture did not tell.

use std::time::{Duration, Instant};

use crate::picture::{Picture, is_other};

/// How long a picture must stand still before any doubt. Doubled each time the doubt was wrong, as
/// asking for the capture again costs the clip a picture or two.
const PATIENCE: Duration = Duration::from_secs(5);

/// To see whether anything moves.
const LOOK: Duration = Duration::from_secs(1);

/// For a new capture to give its picture.
const SETTLE: Duration = Duration::from_secs(1);

/// Once could be a game that changed its picture at that very moment.
const PROOFS: u32 = 2;

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Wait,
    /// Start to look at the pictures.
    Look,
    /// Ask Windows for the screen again.
    Renew,
    /// Stop looking, the capture works or nothing proves otherwise.
    Trust,
    /// Stop looking, the capture is dead.
    Dead,
}

#[derive(Clone, Copy)]
enum State {
    Trusting,
    Looking(Instant),
    Settling(Instant),
}

pub struct Doubt {
    /// The process covering the screen.
    app: Option<u32>,
    patience: Duration,
    state: State,
    /// The picture that stood still before the capture was asked for again.
    before: Option<Vec<u8>>,
    proofs: u32,
}

impl Default for Doubt {
    fn default() -> Self {
        Self { app: None, patience: PATIENCE, state: State::Trusting, before: None, proofs: 0 }
    }
}

impl Doubt {
    pub fn is_looking(&self) -> bool {
        !matches!(self.state, State::Trusting)
    }

    /// `app`: the process whose capture may be in doubt, if any. `is_still` tells whether its picture
    /// stood still for that long. `take` gives what was seen since the last call, and the last picture.
    pub fn update(
        &mut self,
        now: Instant,
        app: Option<u32>,
        is_still: impl FnOnce(Duration) -> bool,
        take: impl FnOnce() -> (Picture, Vec<u8>),
    ) -> Step {
        if app != self.app {
            let was_looking = self.is_looking();
            *self = Self { app, ..Self::default() };
            return if was_looking { Step::Trust } else { Step::Wait };
        }
        match self.state {
            State::Trusting if app.is_some() && is_still(self.patience) => {
                self.state = State::Looking(now);
                Step::Look
            }
            State::Looking(since) if now - since >= LOOK => {
                let (picture, points) = take();
                if picture.frames < 2 || picture.changed > 0 {
                    return self.trust();
                }
                if let Some(before) = &self.before {
                    if !is_other(before, &points) {
                        return self.trust();
                    }
                    self.proofs += 1;
                    if self.proofs == PROOFS {
                        *self = Self { app, ..Self::default() };
                        return Step::Dead;
                    }
                }
                self.before = Some(points);
                self.state = State::Settling(now);
                Step::Renew
            }
            State::Settling(since) if now - since >= SETTLE => {
                // The gap between both captures does not count.
                let _ = take();
                self.state = State::Looking(now);
                Step::Wait
            }
            _ => Step::Wait,
        }
    }

    fn trust(&mut self) -> Step {
        *self = Self { app: self.app, patience: self.patience * 2, ..Self::default() };
        Step::Trust
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAME: Option<u32> = Some(42);

    /// Plays a game, seen through a capture that gives `picture(time, asked)`, where `asked` counts how
    /// often it was asked for again. Returns each step but the waits, with its time in tenths of a second.
    fn play(doubt: &mut Doubt, tenths: u32, picture: impl Fn(u32, u32) -> u8) -> Vec<(u32, Step)> {
        let start = Instant::now();
        let (mut steps, mut renewed, mut seen, mut still_since) = (Vec::new(), 0, Vec::new(), 0);
        for tenth in 0..tenths {
            let now = picture(tenth, renewed);
            if tenth > 0 && now != picture(tenth - 1, renewed) {
                still_since = tenth;
            }
            seen.push(now);
            let still = Duration::from_millis(100) * (tenth - still_since);
            let take = || {
                let seen = std::mem::take(&mut seen);
                let changed = seen.windows(2).filter(|pair| pair[0] != pair[1]).count() as u32;
                let last = vec![*seen.last().unwrap(); 100];
                (Picture { frames: seen.len() as u32, changed, black: 0 }, last)
            };
            let step = doubt.update(start + Duration::from_millis(100) * tenth, GAME, |long| still >= long, take);
            if step == Step::Renew {
                renewed += 1;
                still_since = tenth;
            }
            if step != Step::Wait {
                steps.push((tenth, step));
            }
        }
        steps
    }

    #[test]
    fn a_game_that_moves_is_never_doubted() {
        assert_eq!(play(&mut Doubt::default(), 600, |time, _| time as u8), []);
    }

    #[test]
    fn a_capture_stuck_on_one_picture_is_dead() {
        // Each new capture shows where the game was by then.
        let steps = play(&mut Doubt::default(), 105, |_, asked| asked as u8 * 50);
        let found: Vec<_> = steps.iter().map(|(_, step)| step).collect();
        assert_eq!(found, [&Step::Look, &Step::Renew, &Step::Renew, &Step::Dead]);
        assert!(steps[3].0 <= 105, "{steps:?}");
    }

    #[test]
    fn a_game_that_stands_still_is_left_alone_for_longer_and_longer() {
        let steps = play(&mut Doubt::default(), 600, |_, _| 90);
        let looks: Vec<_> = steps.iter().filter(|(_, step)| *step == Step::Look).map(|(time, _)| *time).collect();
        assert_eq!(looks.len(), 3, "{steps:?}");
        assert!(looks[2] - looks[1] > looks[1] - looks[0], "{steps:?}");
        assert!(steps.iter().all(|(_, step)| *step != Step::Dead));
    }

    #[test]
    fn a_game_that_changes_its_picture_once_is_not_proof_enough() {
        // A loading screen gives way to another one while the capture is asked for again.
        let steps = play(&mut Doubt::default(), 120, |time, _| if time < 62 { 20 } else { 200 });
        assert!(steps.iter().all(|(_, step)| *step != Step::Dead), "{steps:?}");
    }

    #[test]
    fn leaving_the_game_ends_the_look() {
        let (mut doubt, start) = (Doubt::default(), Instant::now());
        let none = || (Picture::default(), Vec::new());
        assert_eq!(doubt.update(start, GAME, |_| true, none), Step::Wait);
        assert_eq!(doubt.update(start, GAME, |_| true, none), Step::Look);
        assert_eq!(doubt.update(start, None, |_| true, none), Step::Trust);
        assert_eq!(doubt.update(start, None, |_| true, none), Step::Wait);
    }
}
