//! Everything the interface of Rollback needs, apart from recording: the library, the previews,
//! the moments that are kept, the exports, the cleanup, the move of clips, and the pipe through which
//! it asks for them.
//!
//! Knows nothing of OBS and little of Windows: the engine gives the rest through [`Host`]. It can
//! then be tested on any system.

mod cleanup;
mod core;
mod db;
mod exports;
mod ffmpeg;
mod library;
mod moments;
mod moving;
#[cfg(windows)]
mod pipe;
mod preview;
mod probe;
mod server;
mod settings;
#[cfg(test)]
mod testing;
#[cfg(all(test, unix))]
mod tests;

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::Ordering,
        mpsc::{Sender, channel},
    },
    thread::{self, JoinHandle},
};

use anyhow::{Context, Result};
use chrono::{DateTime, Local};
use serde::Serialize;
use serde_json::Value;

use crate::{core::Core, library::Task, server::Server};

/// What only the system knows.
pub trait Host: Send + Sync + 'static {
    /// Fails when the engine would refuse this content of `config.toml`.
    fn check_settings(&self, text: &str) -> Result<()>;

    /// Free bytes, then all the bytes, of the disk that holds an existing folder.
    fn space(&self, folder: &Path) -> Result<(u64, u64)>;

    fn same_disk(&self, a: &Path, b: &Path) -> bool;

    /// A number that tells apart the disks that take the same letter in turn. `None` when the disk
    /// is not there. The path may not exist.
    fn disk(&self, path: &Path) -> Option<u32>;

    /// Fails when the file cannot go to the recycle bin. Never deletes it for good.
    fn recycle(&self, file: &Path) -> Result<()>;

    /// Bytes used by the engine, without the buffer.
    fn engine_memory(&self) -> u64;

    /// What the settings can record instead of following Windows. Only what is plugged now.
    fn sound_devices(&self) -> Result<SoundDevices>;

    /// Plays the sound of a saved clip, at a volume from 0 to 100. Returns at once.
    fn preview_alert(&self, volume: u32);

    /// Kept by Windows, where the user can change it too: read each time, never remembered.
    fn starts_with_windows(&self) -> bool;
    fn start_with_windows(&self, start: bool) -> Result<()>;
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundDevices {
    pub outputs: Vec<SoundDevice>,
    pub microphones: Vec<SoundDevice>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundDevice {
    pub id: String,
    pub name: String,
    /// The one of Windows.
    pub is_default: bool,
}

pub struct Options {
    /// Holds `config.toml`, and will hold the library and the previews.
    pub data_dir: PathBuf,
    /// Where clips go when the settings name no other folder.
    pub default_folder: PathBuf,
    pub ffmpeg: PathBuf,
    /// Name of the pipe, as given by [`pipe_name`].
    pub pipe: String,
}

/// State of the recording, about once per second.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// False while the figures below are only a cautious guess.
    pub measured: bool,
    /// What the buffer holds right now.
    pub buffer_seconds: f64,
    pub buffer_bytes: u64,
    /// The most that the buffer may take with the current settings, then in memory and on the disk.
    pub max_bytes: u64,
    pub memory_bytes: u64,
    pub disk_bytes: u64,
    /// The settings ask for the disk, which is too full or too slow.
    pub disk_refused: bool,
    /// Bytes per second with the current settings, on average and in busy scenes.
    pub clip_rate: u64,
    pub busy_rate: u64,
    pub screen_width: u32,
    pub screen_height: u32,
    /// Frames per second that the screen and the encoder allow.
    pub max_fps: f64,
    pub width: u32,
    pub height: u32,
    /// The rate in use.
    pub fps: f64,
    pub codec: String,
    /// The shortcut works. False when another program holds it.
    pub shortcut: bool,
    pub paused: bool,
    /// A program covers the whole screen: heavy work waits.
    pub game_in_front: bool,
}

/// A clip that was just written.
pub struct Saved {
    pub path: PathBuf,
    pub app: String,
    pub taken_at: DateTime<Local>,
    /// The game asked Windows to hide it from recordings: the clip shows what is behind it.
    pub game_hidden: bool,
}

/// Why the last clip was not saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Problem {
    DiskFull,
    NotSaved,
}

/// The name of the pipe, which the interface finds by itself. One per Windows user.
pub fn pipe_name(user: &str) -> String {
    let user: String = user.to_lowercase().bytes().map(|byte| format!("{byte:02x}")).collect();
    format!(r"\\.\pipe\rollback-{user}")
}

/// Stops everything when dropped. Unfinished work resumes at the next start, except an export.
pub struct Services {
    core: Arc<Core>,
    tasks: Sender<Task>,
    threads: Vec<JoinHandle<()>>,
}

impl Services {
    pub fn start(options: Options, host: impl Host) -> Result<Self> {
        let pipe = options.pipe.clone();
        let core = Arc::new(Core::new(options, Box::new(host))?);
        let (tasks, incoming) = channel();
        let server = Arc::new(Server { core: Arc::clone(&core), tasks: tasks.clone() });

        let spawn = |name: &str, work: Box<dyn FnOnce(&Core) + Send>| {
            let core = Arc::clone(&core);
            thread::Builder::new().name(name.into()).spawn(move || work(&core)).context("starting a thread")
        };
        let threads = vec![
            spawn("library", Box::new(move |core| library::run(core, &incoming)))?,
            spawn("previews", Box::new(library::run_previews))?,
            spawn("moves", Box::new(moving::run))?,
        ];
        // Never joined: it waits for the interface, and holds nothing to finish.
        thread::Builder::new().name("pipe".into()).spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_io()
                .build()
                .map_err(Into::into)
                .and_then(|runtime| runtime.block_on(server.listen(&pipe)));
            if let Err(error) = result {
                log::error!("The interface cannot connect: {error:#}");
            }
        })?;
        Ok(Self { core, tasks, threads })
    }

    /// Returns at once, like the two next ones: the work is done elsewhere.
    pub fn clip_saved(&self, saved: Saved) {
        self.send(Task::Saved(saved));
    }

    pub fn save_failed(&self, problem: Problem) {
        self.send(Task::Failed(problem));
    }

    pub fn set_status(&self, status: Status) {
        self.core.set_status(status);
    }

    /// A cut, an export or a move is going on: not a good time to restart.
    pub fn is_busy(&self) -> bool {
        self.core.moments.is_busy()
            || self.core.exports.is_busy()
            || !self.core.db().moves().unwrap_or_default().is_empty()
    }

    /// The only work that stopping would lose.
    pub fn is_exporting(&self) -> bool {
        self.core.exports.is_busy()
    }

    pub fn has_interface(&self) -> bool {
        self.core.is_watched()
    }

    /// The user is adjusting a clip, or waits for the end of something.
    pub fn is_interface_working(&self) -> bool {
        self.has_interface() && (self.core.viewed_clip().is_some() || self.is_busy())
    }

    /// The interface remembers where it is, then ends. What the services are doing goes on.
    pub fn close_interface(&self) {
        self.core.send("leave", &Value::Null);
    }

    /// The same, when Rollback itself ends: call it while the services still answer. An interface that loses
    /// the engine without this stays open and offers to start it again.
    pub fn quit_interface(&self) {
        self.core.send("quit", &Value::Null);
    }

    fn send(&self, task: Task) {
        let _ = self.tasks.send(task);
        self.core.library_signal.notify();
    }
}

impl Drop for Services {
    fn drop(&mut self) {
        self.core.quit.store(true, Ordering::Relaxed);
        self.core.exports.cancel();
        self.core.wake();
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
        self.core.moments.wait();
        self.core.exports.wait();
    }
}
