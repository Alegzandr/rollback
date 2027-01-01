//! Keeps an installed Rollback up to date from its GitHub releases, and never during a game.
//!
//! Velopack does the installation, the swap of the program's folder and the restart. This
//! module decides when: an update empties the buffer, so it waits for a time when nothing in
//! the buffer matters. A copy that was not installed never updates.

use std::{
    io::{self, Read},
    path::Path,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use serde::Deserialize;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use velopack::{
    Error, UpdateCheck, UpdateManager, VelopackApp, VelopackAsset, VelopackAssetFeed, bundle::Manifest,
    sources::UpdateSource,
};

use crate::system;

/// GitHub redirects this to the latest release, without the hourly limit of its API.
/// Drafts and pre-releases are never the latest.
const RELEASES: &str = "https://github.com/Alegzandr/rollback/releases/latest/download/";

const PACKAGE_ID: &str = "RollbackApp";

const INTERFACE: &str = "Rollback-UI.exe";

/// The engine runs for days, a check at launch is not enough.
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);

/// After a failure: the PC may have started before its network.
const RETRY: Duration = Duration::from_secs(10 * 60);

/// Between two looks at whether the game is over, before a download.
const GAME_CHECK: Duration = Duration::from_secs(30);

const FEED_TIMEOUT: Duration = Duration::from_secs(10);
const PACKAGE_TIMEOUT: Duration = Duration::from_secs(30 * 60);

/// Just after the launch, the buffer holds nothing yet.
const FRESH: Duration = Duration::from_secs(2 * 60);

/// Nobody is at the PC after this long, even with a very short buffer.
const AWAY: Duration = Duration::from_secs(10 * 60);

/// Whether the updater itself started this process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Restarted(bool);

/// Answers the calls of the installer, which end the process here. Call before anything else.
pub fn answer_installer() -> Restarted {
    let mut restarted = false;
    VelopackApp::build()
        // Done by `app::run`, which first looks at the options.
        .set_auto_apply_on_startup(false)
        .on_after_install_fast_callback(|_| {
            // Not after an update, and never over a choice of the user.
            let _ = system::join_startup();
        })
        .on_before_uninstall_fast_callback(|_| {
            system::leave_startup();
        })
        .on_restarted(|_| restarted = true)
        .run();
    Restarted(restarted)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// Runs from a folder that the installer did not make.
    NotInstalled,
    UpToDate,
    Checking,
    Downloading,
    /// On the disk, in this version. Applied by itself when the time is right.
    Ready(String),
    Failed,
}

/// What decides whether an update may empty the buffer.
pub struct Moment {
    /// Since the engine started.
    pub running: Duration,
    /// Length of the buffer.
    pub buffer: Duration,
}

struct Shared {
    state: Mutex<State>,
    /// The user clicked on "Update".
    asked: AtomicBool,
}

impl Shared {
    fn set(&self, state: State) {
        *self.state.lock().unwrap_or_else(PoisonError::into_inner) = state;
    }
}

pub struct Updater {
    shared: Arc<Shared>,
    manager: Option<UpdateManager>,
    wake: Sender<()>,
}

impl Updater {
    /// `source` replaces the GitHub releases, for the tests.
    pub fn new(restarted: Restarted, source: Option<&str>) -> Self {
        let shared = Arc::new(Shared { state: Mutex::new(State::NotInstalled), asked: AtomicBool::new(false) });
        let (wake, asked) = mpsc::channel();
        let releases = Releases { base: source.unwrap_or(RELEASES).to_owned() };
        let manager = match UpdateManager::new(releases, None, None) {
            Ok(manager) => manager,
            Err(error) => {
                log::info!("Not installed, so without updates: {error}");
                return Self { shared, manager: None, wake };
            }
        };
        log::info!("Installed as version {}", manager.get_current_version_as_string());

        // Applying it failed. Kept, it would fail at each launch and hide the next versions.
        let refused = restarted.0.then(|| manager.get_update_pending_restart()).flatten();
        if let Some(package) = &refused {
            log::error!("Version {} could not be applied", package.Version);
            delete_package(package);
        }
        shared.set(State::UpToDate);
        let updater = Self { shared, manager: Some(manager), wake };
        updater.start(asked, refused.map(|package| package.Version));
        updater
    }

    fn start(&self, asked: Receiver<()>, refused: Option<String>) {
        let (Some(manager), shared) = (self.manager.clone(), self.shared.clone()) else { return };
        thread::spawn(move || {
            loop {
                let wait = match look(&manager, &shared, refused.as_deref()) {
                    // Nothing more to do before the restart.
                    Ok(Some(version)) => {
                        log::info!("Version {version} is ready");
                        return shared.set(State::Ready(version));
                    }
                    Ok(None) => {
                        shared.set(State::UpToDate);
                        CHECK_EVERY
                    }
                    Err(error) => {
                        log::warn!("No update for now: {error:#}");
                        shared.set(State::Failed);
                        RETRY
                    }
                };
                // Answered: a later version must not come in the middle of something.
                shared.asked.store(false, Ordering::Relaxed);
                if asked.recv_timeout(wait) == Err(RecvTimeoutError::Disconnected) {
                    return;
                }
            }
        });
    }

    pub fn state(&self) -> State {
        self.shared.state.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// The user wants the update now: looks for one, then applies it without waiting for the
    /// PC to be left alone. Still not over a game.
    pub fn request(&self) {
        self.shared.asked.store(true, Ordering::Relaxed);
        let _ = self.wake.send(());
    }

    /// Whether to quit now for the update. Cheap while there is none.
    pub fn should_apply(&self, moment: &Moment) -> bool {
        if !matches!(self.state(), State::Ready(_)) {
            return false;
        }
        let covered = system::something_covers_screen();
        if covered {
            // An old click must not empty the buffer right after the game that followed it.
            self.shared.asked.store(false, Ordering::Relaxed);
        }
        let asked = self.shared.asked.load(Ordering::Relaxed);
        // Reading the list of programs is the slow part, so it comes last.
        may_empty_buffer(moment, asked, covered, system::untouched_for()) && (asked || !system::is_running(INTERFACE))
    }

    /// Has the updater wait for the end of this process, replace the program and start it again
    /// with these options. When this returns true, quit.
    pub fn apply(&self, options: &[String]) -> bool {
        let Some(manager) = &self.manager else { return false };
        let Some(package) = manager.get_update_pending_restart() else { return false };
        log::info!("Updating to version {}", package.Version);
        if let Err(error) = manager.wait_exit_then_apply_updates(&package, true, true, options) {
            log::error!("The updater does not start: {error}");
            // Tried again at the next launch only.
            self.shared.set(State::Failed);
            return false;
        }
        true
    }
}

/// Finds an update and downloads it. Returns its version once it is on the disk.
fn look(manager: &UpdateManager, shared: &Shared, refused: Option<&str>) -> Result<Option<String>> {
    // Left by an earlier run.
    if let Some(package) = manager.get_update_pending_restart() {
        return Ok(Some(package.Version));
    }
    shared.set(State::Checking);
    let UpdateCheck::UpdateAvailable(update) = manager.check_for_updates().context("reading the releases")? else {
        return Ok(None);
    };
    let version = update.TargetFullRelease.Version.clone();
    if refused == Some(version.as_str()) {
        log::debug!("Version {version} is left for the next launch");
        return Ok(None);
    }
    log::info!("Version {version} is available");
    // A download would slow an online game down.
    while system::something_covers_screen() {
        thread::sleep(GAME_CHECK);
    }
    shared.set(State::Downloading);
    let start = Instant::now();
    manager.download_updates(&update, None).context("downloading the update")?;
    log::info!("Version {version} downloaded in {:.1} s", start.elapsed().as_secs_f32());
    Ok(Some(version))
}

/// `covered`: a game or a film is in front, over the whole screen.
fn may_empty_buffer(moment: &Moment, asked: bool, covered: bool, untouched: Duration) -> bool {
    let nothing_to_lose = moment.running < FRESH || untouched >= moment.buffer.max(AWAY);
    !covered && (asked || nothing_to_lose)
}

/// The feed that the release workflow writes.
#[derive(Deserialize)]
struct Feed {
    /// The only version that the difference package starts from. Velopack does not check it.
    #[serde(rename = "DeltaFrom")]
    delta_from: Option<String>,
    #[serde(flatten)]
    assets: VelopackAssetFeed,
}

pub fn get(address: &str, timeout: Duration) -> Result<ureq::Body, ureq::Error> {
    // The certificates of Windows, which an antivirus or a company may add to.
    let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier);
    let agent = ureq::Agent::config_builder().tls_config(tls.build()).timeout_global(Some(timeout));
    // Wherever it redirects to. Only the tests start from something else, on this PC.
    let agent = agent.https_only(!address.starts_with("http://127.0.0.1:")).build();
    Ok(ureq::Agent::from(agent).get(address).call()?.into_body())
}

struct Releases {
    base: String,
}

impl Releases {
    fn get(&self, name: &str, timeout: Duration) -> Result<ureq::Body, Error> {
        Ok(get(&format!("{}{name}", self.base), timeout).map_err(io::Error::other)?)
    }
}

impl UpdateSource for Releases {
    fn get_release_feed(&self, channel: &str, app: &Manifest, _: &str) -> Result<VelopackAssetFeed, Error> {
        let text =
            self.get(&format!("releases.{channel}.json"), FEED_TIMEOUT)?.read_to_string().map_err(io::Error::other)?;
        read_feed(&text, &app.version.to_string())
    }

    fn download_release_entry(&self, asset: &VelopackAsset, file: &Path, _: Option<Sender<i16>>) -> Result<(), Error> {
        log::info!("Downloading {}, {} MB", asset.FileName, asset.Size / 1_000_000);
        // Velopack then checks the size and the hash.
        let mut body = self.get(&asset.FileName, PACKAGE_TIMEOUT)?;
        // Nothing longer than announced goes to the disk, where one byte too many is enough to refuse it.
        io::copy(&mut body.as_reader().take(asset.Size.saturating_add(1)), &mut std::fs::File::create(file)?)?;
        Ok(())
    }
}

/// Keeps what this version can use and check.
fn read_feed(text: &str, installed: &str) -> Result<VelopackAssetFeed, Error> {
    let Feed { delta_from, mut assets } = serde_json::from_str(text)?;
    assets.Assets.retain(|asset| {
        let bare = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_');
        asset.PackageId == PACKAGE_ID
            // Velopack would settle for SHA-1.
            && asset.SHA256.len() == 64
            // Added to an address and to a folder.
            && asset.FileName.ends_with(".nupkg")
            && asset.FileName.chars().all(bare)
            && (asset.Type == "Full" || delta_from.as_deref() == Some(installed))
    });
    Ok(assets)
}

fn delete_package(package: &VelopackAsset) {
    let deleted = system::program_dir()
        .and_then(|dir| dir.parent().map(|root| root.join("packages")).context("no parent folder"))
        .and_then(|packages| Ok(std::fs::remove_file(packages.join(&package.FileName))?));
    if let Err(error) = deleted {
        log::warn!("Could not delete {}: {error:#}", package.FileName);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    fn may(running: Duration, buffer: Duration, asked: bool, covered: bool, untouched: Duration) -> bool {
        may_empty_buffer(&Moment { running, buffer }, asked, covered, untouched)
    }

    #[test]
    fn a_game_is_never_interrupted() {
        for asked in [false, true] {
            assert!(!may(MINUTE, 5 * MINUTE, asked, true, Duration::ZERO));
            assert!(!may(600 * MINUTE, 5 * MINUTE, asked, true, 60 * MINUTE));
        }
    }

    #[test]
    fn the_buffer_is_only_emptied_when_nothing_in_it_matters() {
        let hours = 600 * MINUTE;
        // Just started.
        assert!(may(MINUTE, 5 * MINUTE, false, false, Duration::ZERO));
        // In use.
        assert!(!may(hours, 5 * MINUTE, false, false, MINUTE));
        // Left alone, but the buffer still holds what came before.
        assert!(!may(hours, 20 * MINUTE, false, false, 15 * MINUTE));
        assert!(may(hours, 20 * MINUTE, false, false, 20 * MINUTE));
        // A very short buffer does not make a short absence long.
        assert!(!may(hours, MINUTE / 4, false, false, MINUTE));
        // The user decided.
        assert!(may(hours, 5 * MINUTE, true, false, Duration::ZERO));
    }

    fn names(text: &str, installed: &str) -> Vec<String> {
        read_feed(text, installed).unwrap().Assets.into_iter().map(|asset| asset.FileName).collect()
    }

    fn feed(id: &str, name: &str, sha256: &str) -> String {
        let asset = |kind: &str, name: &str| {
            format!(
                r#"{{"PackageId":"{id}","Version":"0.2.0","Type":"{kind}","FileName":"{name}","SHA1":"","SHA256":"{sha256}","Size":1}}"#
            )
        };
        format!(r#"{{"DeltaFrom":"0.1.0","Assets":[{},{}]}}"#, asset("Full", name), asset("Delta", "delta.nupkg"))
    }

    #[test]
    fn a_difference_is_only_offered_to_the_version_it_starts_from() {
        let text = feed(PACKAGE_ID, "full.nupkg", &"a".repeat(64));
        assert_eq!(names(&text, "0.1.0"), ["full.nupkg", "delta.nupkg"]);
        assert_eq!(names(&text, "0.0.9"), ["full.nupkg"]);
        let without = text.replace(r#""DeltaFrom":"0.1.0","#, "");
        assert_eq!(names(&without, "0.1.0"), ["full.nupkg"]);
    }

    #[test]
    fn what_cannot_be_checked_is_ignored() {
        let hash = "a".repeat(64);
        assert!(names(&feed("Other", "full.nupkg", &hash), "0.0.9").is_empty());
        assert!(names(&feed(PACKAGE_ID, "full.nupkg", ""), "0.0.9").is_empty());
        assert!(names(&feed(PACKAGE_ID, "../full.nupkg", &hash), "0.0.9").is_empty());
        assert!(read_feed("not a feed", "0.1.0").is_err());
    }
}
