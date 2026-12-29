//! The programs that OBS's game capture must never enter.
//!
//! The list is built in, and a newer copy is read from the website, so that a game added to it
//! is left alone without waiting for a new version of Rollback. That copy can only add
//! programs: whatever it holds, those of the built-in list stay out.

use std::{
    path::Path,
    sync::{Mutex, PoisonError},
    thread,
    time::Duration,
};

use anyhow::{Context, Result, ensure};

use crate::update;

const BUILT_IN: &str = include_str!("../no-game-capture.txt");

/// Published by `.github/workflows/site.yml`. Installed copies ask for this address: never move it.
const PUBLISHED: &str = "https://rollback.alegzandr.com/no-game-capture.txt";

const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// After a failure: the PC may have started before its network.
const RETRY: Duration = Duration::from_secs(10 * 60);
const TIMEOUT: Duration = Duration::from_secs(10);
const MAX_BYTES: u64 = 256 * 1024;

/// The text of the last list read from the website.
static DOWNLOADED: Mutex<String> = Mutex::new(String::new());

/// Takes the copy that an earlier run kept, then follows the website. `source` replaces its
/// address, for the tests.
pub fn follow(data_dir: &Path, source: Option<&str>) {
    let kept = data_dir.join("no-game-capture.txt");
    let source = source.unwrap_or(PUBLISHED).to_owned();
    if let Ok(text) = std::fs::read_to_string(&kept)
        && check(&text).is_ok()
    {
        set(text);
    }
    thread::spawn(move || {
        loop {
            thread::sleep(match download(&source, &kept) {
                Ok(()) => CHECK_EVERY,
                Err(error) => {
                    log::warn!("The list of excluded games stays as it is: {error:#}");
                    RETRY
                }
            });
        }
    });
}

pub fn is_excluded(executable: &str) -> bool {
    holds(BUILT_IN, executable) || holds(&DOWNLOADED.lock().unwrap_or_else(PoisonError::into_inner), executable)
}

fn set(text: String) {
    *DOWNLOADED.lock().unwrap_or_else(PoisonError::into_inner) = text;
}

fn download(source: &str, kept: &Path) -> Result<()> {
    let body = update::get(source, TIMEOUT)?;
    let text = body.into_with_config().limit(MAX_BYTES).read_to_string().context("reading the list")?;
    check(&text)?;
    log::info!(
        "List of excluded games: {} built in, {} published",
        programs(BUILT_IN).count(),
        programs(&text).count()
    );
    let written = std::fs::write(kept, &text);
    set(text);
    written.with_context(|| format!("writing {}", kept.display()))
}

/// Refuses what is not the list, such as the login page of a hotel. `site/build.mjs` refuses to
/// publish the same.
fn check(text: &str) -> Result<()> {
    ensure!(programs(text).next().is_some(), "the list is empty");
    for program in programs(text) {
        let name = program.to_ascii_lowercase();
        ensure!(name.ends_with(".exe") && !name.contains(['/', '\\', '<', '>']), "not a program: {program}");
    }
    Ok(())
}

fn programs(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter_map(|line| line.split('#').next()).map(str::trim).filter(|program| !program.is_empty())
}

fn holds(text: &str, executable: &str) -> bool {
    programs(text).any(|program| program.eq_ignore_ascii_case(executable))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excluded_games_ignore_case_and_comments() {
        assert!(is_excluded("CS2.exe"));
        assert!(is_excluded("destiny2.exe"));
        assert!(!is_excluded("osu!.exe"));
        assert!(!is_excluded(""));
    }

    #[test]
    fn the_published_list_only_adds_games() {
        set("# Nothing about the others.\nNew Game.exe # Its source".into());
        assert!(is_excluded("new game.exe"));
        assert!(is_excluded("cs2.exe"));
    }

    #[test]
    fn only_a_list_of_programs_is_accepted() {
        assert!(check(BUILT_IN).is_ok());
        assert!(check("Game.exe\r\n").is_ok());
        for text in ["", "# Nothing", "<!DOCTYPE html>\n<title>Log in</title>", "Game.exe\nC:\\Games\\Other.exe"] {
            assert!(check(text).is_err(), "{text}");
        }
    }
}
