//! Closes the window of Rollback when a game comes to the front, to give its memory back to the game.
//! Opens it again once the game has ended, only if the user was in the middle of something.

/// What the window is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Window {
    Closed,
    /// Just looking at the clips or the settings.
    Open,
    /// Adjusting a clip, or waiting for the end of an export or a move.
    Working,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Close,
    Open,
}

#[derive(Default)]
pub struct Follower {
    /// The game in front a moment ago.
    front: Option<u32>,
    resume: Option<Resume>,
}

struct Resume {
    /// The process to wait for.
    game: u32,
    /// The window takes a moment to close.
    closed: bool,
}

impl Follower {
    /// `front`: the game in front, by its process.
    pub fn follow(&mut self, front: Option<u32>, window: Window, is_running: impl Fn(u32) -> bool) -> Option<Action> {
        let arrived = front.filter(|_| front != self.front);
        self.front = front;
        if let Some(game) = arrived
            && window != Window::Closed
        {
            self.resume = (window == Window::Working).then_some(Resume { game, closed: false });
            return Some(Action::Close);
        }

        let resume = self.resume.as_mut()?;
        match (window, resume.closed) {
            (Window::Closed, _) => resume.closed = true,
            // The user opened it meanwhile, and decides from there.
            (_, true) => {
                self.resume = None;
                return None;
            }
            _ => {}
        }
        if is_running(resume.game) {
            return None;
        }
        if let Some(game) = front {
            // A launcher gave way to its game.
            resume.game = game;
            return None;
        }
        let closed = resume.closed;
        self.resume = None;
        closed.then_some(Action::Open)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAME: u32 = 7;
    const OTHER: u32 = 8;

    #[test]
    fn a_window_at_work_comes_back_after_the_game() {
        let mut follower = Follower::default();
        assert_eq!(follower.follow(None, Window::Working, |_| true), None);
        assert_eq!(follower.follow(Some(GAME), Window::Working, |_| true), Some(Action::Close));
        assert_eq!(follower.follow(Some(GAME), Window::Working, |_| true), None, "asked once");
        assert_eq!(follower.follow(Some(GAME), Window::Closed, |_| true), None);
        assert_eq!(follower.follow(None, Window::Closed, |_| true), None, "the game is only out of sight");
        assert_eq!(follower.follow(None, Window::Closed, |_| false), Some(Action::Open));
        assert_eq!(follower.follow(None, Window::Closed, |_| false), None, "opened once");
    }

    #[test]
    fn any_other_window_stays_closed() {
        for window in [Window::Closed, Window::Open] {
            let mut follower = Follower::default();
            let closes = (window == Window::Open).then_some(Action::Close);
            assert_eq!(follower.follow(Some(GAME), window, |_| true), closes);
            assert_eq!(follower.follow(Some(GAME), Window::Closed, |_| true), None);
            assert_eq!(follower.follow(None, Window::Closed, |_| false), None);
        }
    }

    #[test]
    fn a_window_opened_during_the_game_decides() {
        let mut follower = Follower::default();
        follower.follow(Some(GAME), Window::Working, |_| true);
        follower.follow(Some(GAME), Window::Closed, |_| true);
        // Over the game, then closed by hand.
        assert_eq!(follower.follow(None, Window::Open, |_| true), None);
        assert_eq!(follower.follow(None, Window::Closed, |_| false), None);
        // Or left open when the player goes back to the game.
        assert_eq!(follower.follow(Some(GAME), Window::Working, |_| true), Some(Action::Close));
    }

    #[test]
    fn a_launcher_gives_way_to_its_game() {
        let mut follower = Follower::default();
        follower.follow(Some(GAME), Window::Working, |_| true);
        follower.follow(Some(GAME), Window::Closed, |_| true);
        assert_eq!(follower.follow(Some(OTHER), Window::Closed, |game| game == OTHER), None);
        assert_eq!(follower.follow(None, Window::Closed, |game| game == OTHER), None);
        assert_eq!(follower.follow(None, Window::Closed, |_| false), Some(Action::Open));
    }
}
