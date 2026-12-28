//! Tells when a game is in true exclusive fullscreen, which hides it from screen capture.
//!
//! Since Windows 11 24H2, such a game takes the screen away from desktop duplication: OBS loses
//! the capture, retries every 3 seconds and loses it again at once. Its capture is then empty,
//! which a game that merely stands still never causes.

use std::time::{Duration, Instant};

/// Longer than OBS's 3 second retry, so that a capture lost once, when the display mode changes
/// for example, does not count.
const LOST: Duration = Duration::from_secs(5);

/// OBS may get a single image from a retry. The capture is only back once it lasts.
const BACK: Duration = Duration::from_secs(1);

/// Games OBS's game capture must not enter.
const EXCLUDED: &str = include_str!("../no-game-capture.txt");

pub fn is_excluded(executable: &str) -> bool {
    EXCLUDED
        .lines()
        .filter_map(|line| line.split('#').next())
        .map(str::trim)
        .any(|excluded| !excluded.is_empty() && excluded.eq_ignore_ascii_case(executable))
}

#[derive(Default)]
pub struct Detector {
    /// The process covering the screen.
    app: Option<u32>,
    empty_since: Option<Instant>,
    picture_since: Option<Instant>,
    /// The last process seen in exclusive fullscreen, recognized at once when it comes back.
    known: Option<u32>,
}

impl Detector {
    /// `app` is the process covering the whole screen, if any. `empty` tells that the screen
    /// capture has nothing to show. Returns whether `app` is in exclusive fullscreen.
    pub fn update(&mut self, now: Instant, app: Option<u32>, empty: bool) -> bool {
        if app != self.app {
            *self = Self { app, known: self.known, ..Self::default() };
        }
        if empty {
            self.picture_since = None;
            self.empty_since.get_or_insert(now);
        } else {
            self.picture_since.get_or_insert(now);
            if self.has_picture(now) {
                self.empty_since = None;
            }
        }
        let (Some(app), Some(since)) = (app, self.empty_since) else { return false };
        if self.known != Some(app) && now - since >= LOST {
            self.known = Some(app);
        }
        self.known == Some(app)
    }

    /// The screen capture works, and not just for one image.
    pub fn has_picture(&self, now: Instant) -> bool {
        self.picture_since.is_some_and(|since| now - since >= BACK)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAME: Option<u32> = Some(42);

    /// Feeds one state every 100 ms, and returns when exclusive fullscreen was first seen.
    fn first_seen(detector: &mut Detector, start: Instant, states: &[(Option<u32>, bool)]) -> Option<usize> {
        let mut seen = None;
        for (step, &(app, empty)) in states.iter().enumerate() {
            let now = start + Duration::from_millis(100) * step as u32;
            if detector.update(now, app, empty) && seen.is_none() {
                seen = Some(step);
            }
        }
        seen
    }

    #[test]
    fn exclusive_game_is_seen_after_five_seconds_despite_single_images() {
        let mut states = vec![(GAME, true); 80];
        states[30].1 = false;
        assert_eq!(first_seen(&mut Detector::default(), Instant::now(), &states), Some(50));
    }

    #[test]
    fn capture_lost_once_is_not_exclusive_fullscreen() {
        let mut states = vec![(GAME, true); 35];
        states.extend(vec![(GAME, false); 50]);
        states.extend(vec![(GAME, true); 35]);
        assert_eq!(first_seen(&mut Detector::default(), Instant::now(), &states), None);
    }

    #[test]
    fn empty_capture_without_a_fullscreen_app_is_ignored() {
        assert_eq!(first_seen(&mut Detector::default(), Instant::now(), &[(None, true); 100]), None);
    }

    #[test]
    fn known_game_is_seen_at_once_when_it_comes_back() {
        let (mut detector, start) = (Detector::default(), Instant::now());
        assert_eq!(first_seen(&mut detector, start, &[(GAME, true); 60]), Some(50));
        let later = start + Duration::from_secs(60);
        assert_eq!(first_seen(&mut detector, later, &[(None, false); 20]), None);
        assert_eq!(first_seen(&mut detector, later + Duration::from_secs(2), &[(GAME, true); 5]), Some(0));
    }

    #[test]
    fn leaving_exclusive_fullscreen_is_seen() {
        let (mut detector, start) = (Detector::default(), Instant::now());
        first_seen(&mut detector, start, &[(GAME, true); 60]);
        let later = start + Duration::from_secs(6);
        first_seen(&mut detector, later, &[(GAME, false); 15]);
        assert!(!detector.update(later + Duration::from_secs(2), GAME, false));
    }

    #[test]
    fn excluded_games_ignore_case_and_comments() {
        assert!(is_excluded("CS2.exe"));
        assert!(is_excluded("destiny2.exe"));
        assert!(!is_excluded("osu!.exe"));
        assert!(!is_excluded(""));
    }
}
