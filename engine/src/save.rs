//! Turns a press of the shortcut into a finished clip, away from the main thread.

use std::{
    fmt,
    fs::{self, File},
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Local};
use rollback_services::{Problem, Saved, Services};

use crate::{
    capture::{Saver, buffered},
    sound::{Sound, play},
    system,
};

/// Always left on the disk.
pub const RESERVE: u64 = 5 * 1024 * 1024 * 1024;

/// An empty buffer makes no clip.
const SHORTEST: Duration = Duration::from_secs(1);

/// What is known when the shortcut is pressed.
pub struct Request {
    pub pressed: Instant,
    pub time: DateTime<Local>,
    pub application: String,
    /// The folder of the settings, if any.
    pub folder: Option<PathBuf>,
    /// The program in front hides from captures. What came before it may still matter.
    pub hidden: bool,
}

pub struct Worker {
    requests: Option<Sender<Request>>,
    done: Receiver<()>,
    pending: usize,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    pub fn start(saver: Saver, default_folder: PathBuf, services: Option<Arc<Services>>) -> Self {
        let (requests, incoming) = channel::<Request>();
        let (finished, done) = channel();
        let thread = thread::spawn(move || {
            for request in incoming {
                match save(&saver, &default_folder, &request) {
                    Ok(path) => {
                        if request.hidden {
                            log::error!("The clip does not show {}, which hides from captures", request.application);
                            play(Sound::Failure);
                        } else {
                            play(Sound::Success);
                        }
                        if let Some(services) = &services {
                            let Request { application: app, time: taken_at, hidden: game_hidden, .. } = request;
                            services.clip_saved(Saved { path, app, taken_at, game_hidden });
                        }
                    }
                    Err(error) => {
                        log::error!("Clip not saved: {error:#}");
                        play(Sound::Failure);
                        if let Some(services) = &services {
                            let full = error.is::<DiskFull>();
                            services.save_failed(if full { Problem::DiskFull } else { Problem::NotSaved });
                        }
                    }
                }
                let _ = finished.send(());
            }
        });
        Self { requests: Some(requests), done, pending: 0, thread: Some(thread) }
    }

    pub fn save(&mut self, request: Request) {
        if self.requests.as_ref().is_some_and(|requests| requests.send(request).is_ok()) {
            self.pending += 1;
        } else {
            log::error!("Clip not saved: the saving thread stopped");
            play(Sound::Failure);
        }
    }

    /// While true, the buffer must not restart.
    pub fn is_busy(&mut self) -> bool {
        self.pending -= self.done.try_iter().count();
        self.pending > 0 && self.thread.as_ref().is_some_and(|thread| !thread.is_finished())
    }
}

impl Drop for Worker {
    /// Lets the clips already asked for finish.
    fn drop(&mut self) {
        self.requests = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn save(saver: &Saver, default_folder: &Path, request: &Request) -> Result<PathBuf> {
    let (length, expected) = buffered();
    ensure!(length >= SHORTEST, "the buffer is still empty");
    let folder = choose_folder(request.folder.as_deref(), default_folder)?;
    let free = system::free_space(folder)?;
    if !fits(free, expected) {
        return Err(DiskFull { free }.into());
    }

    let name = free_name(folder, &file_name(request));
    let waited = request.pressed.elapsed();
    let path = saver.save(folder, &name)?;
    let written = request.pressed.elapsed();
    // Windows only flushes a file open for writing.
    let file = File::options().write(true).open(&path)?;
    // The sound says that the clip is on the disk, not in Windows's cache.
    file.sync_all()?;
    let size = file.metadata()?.len();

    log::info!(
        "Saved {} in {:.1} s: about {:.0} s, {:.1} MB",
        path.display(),
        request.pressed.elapsed().as_secs_f32(),
        length.as_secs_f32(),
        size as f64 / 1e6
    );
    log::info!(
        "Time spent: {:.1} s before OBS, {:.1} s in OBS, {:.1} s for the disk to confirm",
        waited.as_secs_f32(),
        (written - waited).as_secs_f32(),
        (request.pressed.elapsed() - written).as_secs_f32()
    );
    Ok(path)
}

/// The interface explains this one.
#[derive(Debug)]
struct DiskFull {
    free: u64,
}

impl std::error::Error for DiskFull {}

impl fmt::Display for DiskFull {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "the disk is almost full: {:.1} GB free, and Rollback always leaves 5 GB", gigabytes(self.free))
    }
}

/// A clip in the default folder is better than no clip, when a drive is unplugged for example.
fn choose_folder<'a>(chosen: Option<&'a Path>, default: &'a Path) -> Result<&'a Path> {
    if let Some(chosen) = chosen {
        match prepare(chosen) {
            Ok(()) => return Ok(chosen),
            Err(error) => log::warn!("Using {} instead of the chosen folder: {error:#}", default.display()),
        }
    }
    prepare(default)?;
    Ok(default)
}

/// Creates the folder if needed, and makes sure that it accepts files.
fn prepare(folder: &Path) -> Result<()> {
    fs::create_dir_all(folder).with_context(|| format!("creating {}", folder.display()))?;
    let probe = folder.join(".rollback-test");
    File::create(&probe).with_context(|| format!("writing in {}", folder.display()))?;
    fs::remove_file(&probe).with_context(|| format!("writing in {}", folder.display()))
}

fn fits(free: u64, clip: u64) -> bool {
    free >= clip.saturating_add(RESERVE)
}

fn gigabytes(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0 * 1024.0)
}

fn file_name(request: &Request) -> String {
    // OBS replaces what follows a percent sign.
    let application: String = request.application.chars().filter(|c| *c != '%').take(80).collect();
    format!("{}_{application}", request.time.format("%Y-%m-%d_%H-%M-%S"))
}

/// OBS would replace an existing clip.
fn free_name(folder: &Path, name: &str) -> String {
    let is_free = |name: &String| !folder.join(format!("{name}.mp4")).exists();
    let numbered = (2..).map(|number| format!("{name}_{number}"));
    std::iter::once(name.to_owned()).chain(numbered).find(is_free).unwrap_or_else(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn five_gigabytes_stay_free() {
        assert!(fits(6 * GB, GB));
        assert!(!fits(6 * GB - 1, GB));
        assert!(!fits(0, 0));
    }

    #[test]
    fn an_unusable_folder_gives_way_to_the_default_one() {
        let folder = std::env::temp_dir().join(format!("rollback-folder-{}", std::process::id()));
        let (default, chosen) = (folder.join("default"), folder.join("chosen"));
        assert_eq!(choose_folder(None, &default).unwrap(), default);
        assert_eq!(choose_folder(Some(&chosen), &default).unwrap(), chosen);
        // A file stands where the folder should be.
        fs::write(folder.join("file"), "").unwrap();
        assert_eq!(choose_folder(Some(&folder.join("file")), &default).unwrap(), default);
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_clip_never_replaces_another() {
        let folder = std::env::temp_dir().join(format!("rollback-save-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        assert_eq!(free_name(&folder, "clip"), "clip");
        fs::write(folder.join("clip.mp4"), "").unwrap();
        assert_eq!(free_name(&folder, "clip"), "clip_2");
        fs::remove_dir_all(&folder).unwrap();
    }
}
