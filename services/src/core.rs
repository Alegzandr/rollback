//! What every part of the services shares.

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{
        Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::broadcast;

use crate::{
    Host, Options, Problem, Status,
    cleanup::{self, LOW_SPACE, Usage},
    db::{Clip, Db},
    exports,
    ffmpeg::Ffmpeg,
    moments, moving,
    preview::Preview,
    probe::Media,
    settings::{Settings, SettingsFile},
};

/// Start of the name of every unfinished file.
pub const PART: &str = ".rollback-";

/// An unfinished file, deleted if it is still there at the end.
pub struct Part(pub PathBuf);

impl Drop for Part {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Something that was refused, with a code that the interface turns into a sentence.
#[derive(Debug)]
pub struct Refusal(pub &'static str);

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for Refusal {}

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Wakes a thread up before its next round.
#[derive(Default)]
pub struct Signal(Mutex<bool>, Condvar);

impl Signal {
    pub fn notify(&self) {
        *lock(&self.0) = true;
        self.1.notify_all();
    }

    pub fn wait(&self, timeout: Duration) {
        let raised = lock(&self.0);
        let (mut raised, _) =
            self.1.wait_timeout_while(raised, timeout, |raised| !*raised).unwrap_or_else(PoisonError::into_inner);
        *raised = false;
    }
}

/// The limit that Rollback chose, and for which folder: it does not follow the free space.
#[derive(Serialize, Deserialize)]
struct AutoLimit {
    folder: PathBuf,
    limit: u64,
}

pub struct Core {
    pub host: Box<dyn Host>,
    pub default_folder: PathBuf,
    pub cache: PathBuf,
    pub ffmpeg: Ffmpeg,
    pub settings: SettingsFile,
    pub moments: moments::State,
    pub exports: exports::State,
    pub moving: moving::State,
    pub quit: AtomicBool,
    pub library_signal: Signal,
    pub preview_signal: Signal,
    pub move_signal: Signal,
    db: Mutex<Db>,
    /// Held while a file changes place or leaves, and while the library is compared with the
    /// disks: a file on the move must not look deleted.
    pub files: Mutex<()>,
    status: Mutex<Status>,
    pub problem: Mutex<Option<Problem>>,
    /// The game that is missing from the last clip.
    pub hidden_game: Mutex<Option<String>>,
    /// Windows refused to put a clip in the recycle bin.
    pub recycle_failed: AtomicBool,
    /// Deleted a moment ago: the interface still offers to bring them back.
    pub undoable: Mutex<HashSet<i64>>,
    /// Whether each folder can be read. Asking a missing disk may take seconds.
    reachable: Mutex<HashMap<PathBuf, bool>>,
    /// The clip open in the interface.
    viewed: Mutex<Option<i64>>,
    events: broadcast::Sender<String>,
}

impl Core {
    pub fn new(options: Options, host: Box<dyn Host>) -> Result<Self> {
        let cache = options.data_dir.join("previews");
        fs::create_dir_all(&cache).with_context(|| format!("creating {}", cache.display()))?;
        Ok(Self {
            host,
            default_folder: options.default_folder,
            cache,
            ffmpeg: Ffmpeg::new(options.ffmpeg),
            settings: SettingsFile::new(options.data_dir.join("config.toml")),
            moments: moments::State::default(),
            exports: exports::State::default(),
            moving: moving::State::default(),
            quit: AtomicBool::new(false),
            library_signal: Signal::default(),
            preview_signal: Signal::default(),
            move_signal: Signal::default(),
            db: Mutex::new(Db::open(&options.data_dir.join("library.db"))?),
            files: Mutex::new(()),
            status: Mutex::default(),
            problem: Mutex::default(),
            hidden_game: Mutex::default(),
            recycle_failed: AtomicBool::new(false),
            undoable: Mutex::default(),
            reachable: Mutex::default(),
            viewed: Mutex::default(),
            events: broadcast::channel(64).0,
        })
    }

    pub fn db(&self) -> MutexGuard<'_, Db> {
        lock(&self.db)
    }

    pub fn quitting(&self) -> bool {
        self.quit.load(Ordering::Relaxed)
    }

    pub fn status(&self) -> Status {
        lock(&self.status).clone()
    }

    pub fn set_status(&self, status: Status) {
        let mut current = lock(&self.status);
        if *current != status {
            let was_playing = current.game_in_front;
            let playing = status.game_in_front;
            // Ten numbers written as text every second would be for nobody.
            if self.is_watched() {
                self.send("status", &json!(status));
            }
            *current = status;
            drop(current);
            // What waited for the end of the game.
            if was_playing && !playing {
                self.wake();
            }
        }
    }

    pub fn is_playing(&self) -> bool {
        lock(&self.status).game_in_front
    }

    pub fn wake(&self) {
        for signal in [&self.library_signal, &self.preview_signal, &self.move_signal] {
            signal.notify();
        }
    }

    /// Nothing is sent when no interface listens.
    pub fn send(&self, event: &str, data: &Value) {
        if self.is_watched() {
            let _ = self.events.send(json!({ "event": event, "data": data }).to_string());
        }
    }

    /// Whether an interface listens.
    pub fn is_watched(&self) -> bool {
        self.events.receiver_count() > 0
    }

    /// The interface asks for the whole picture again.
    pub fn changed(&self) {
        self.send("changed", &Value::Null);
    }

    pub fn subscribe(&self) -> broadcast::Receiver<String> {
        self.events.subscribe()
    }

    pub fn view(&self, clip: Option<i64>) {
        *lock(&self.viewed) = clip;
        self.move_signal.notify();
        self.preview_signal.notify();
    }

    pub fn viewed_clip(&self) -> Option<Clip> {
        let id = (*lock(&self.viewed))?;
        self.db().clip(id).ok().flatten()
    }

    /// Being watched, cut or exported: its files must stay where they are.
    pub fn is_used(&self, clip: i64) -> bool {
        *lock(&self.viewed) == Some(clip) || self.moments.uses(clip) || self.exports.uses(clip)
    }

    /// The folder of the settings.
    pub fn folder(&self) -> PathBuf {
        self.settings.read().folder.unwrap_or_else(|| self.default_folder.clone())
    }

    pub fn is_reachable(&self, folder: &Path) -> bool {
        if let Some(known) = lock(&self.reachable).get(folder) {
            return *known;
        }
        let found = folder.is_dir();
        lock(&self.reachable).insert(folder.to_owned(), found);
        found
    }

    /// Looks at the known folders again. Returns whether one came or left.
    pub fn check_folders(&self) -> bool {
        let mut known: Vec<_> = lock(&self.reachable).keys().cloned().collect();
        let current = self.folder();
        if !known.contains(&current) {
            known.push(current);
        }
        let found: HashMap<_, _> = known.into_iter().map(|folder| (folder.clone(), folder.is_dir())).collect();
        let mut reachable = lock(&self.reachable);
        let changed = found.iter().any(|(folder, found)| reachable.get(folder).is_some_and(|old| old != found));
        *reachable = found;
        changed
    }

    pub fn preview<'a>(&'a self, clip: &Clip, media: &'a Media) -> Preview<'a> {
        let folder = self.cache.join(clip.preview());
        Preview { ffmpeg: &self.ffmpeg, clip: clip.path(), media, folder }
    }

    /// Bytes that clips may take.
    pub fn limit(&self, settings: &Settings, used: u64) -> u64 {
        if let Some(limit) = settings.max_space {
            return limit;
        }
        let folder = settings.folder.clone().unwrap_or_else(|| self.default_folder.clone());
        let db = self.db();
        let known: Option<AutoLimit> = db.recall("limit").unwrap_or_default();
        if let Some(known) = known.filter(|known| known.folder == folder) {
            return known.limit;
        }
        let Ok((free, disk)) = self.host.space(&folder) else { return 100 * cleanup::GB };
        let limit = cleanup::default_limit(disk, free, used);
        if let Err(error) = db.remember("limit", &AutoLimit { folder, limit }) {
            log::warn!("The limit is not remembered: {error:#}");
        }
        limit
    }

    /// The clips that can be reached, which are the only ones to count.
    pub fn present(&self, clips: Vec<Clip>) -> Vec<Clip> {
        clips.into_iter().filter(|clip| self.is_reachable(&clip.folder)).collect()
    }

    /// Everything the interface shows, in one go.
    pub fn snapshot(&self) -> Result<Value> {
        let clips = self.db().clips()?;
        let list: Vec<_> = clips
            .iter()
            .map(|clip| {
                json!({
                    "id": clip.id,
                    "app": clip.app,
                    "takenAt": clip.taken_at,
                    "duration": clip.media.duration,
                    "width": clip.media.width,
                    "height": clip.media.height,
                    "size": clip.size,
                    "favorite": clip.favorite,
                    "adjusted": clip.adjusted,
                    "preview": clip.preview(),
                    "missing": !self.is_reachable(&clip.folder),
                    "thumbnail": self.preview(clip, &clip.media).has_thumbnail(),
                })
            })
            .collect();

        let settings = self.settings.read();
        let folder = settings.folder.clone().unwrap_or_else(|| self.default_folder.clone());
        let present = self.present(clips);
        let used = present.iter().map(|clip| clip.size).sum();
        let limit = self.limit(&settings, used);
        let usage = Usage::of(&present, limit);
        let excess = cleanup::choose(&present, limit, None);
        let is_reachable = self.is_reachable(&folder);
        let in_use = if is_reachable { &folder } else { &self.default_folder };
        // Before the first clip, the default folder may not exist yet.
        let existing = in_use.ancestors().find(|folder| folder.is_dir()).unwrap_or(in_use);
        let (free, disk) = self.host.space(existing).unwrap_or((0, 0));

        // Taken apart: the library must not be locked twice at once.
        let progress = self.moving.progress(&self.db())?;
        let memory = self.db().recall::<Value>("interface")?;
        Ok(json!({
            "clips": list,
            "space": {
                "used": usage.used,
                "favorites": usage.favorites,
                "limit": limit,
                "free": free,
                "disk": disk,
                "low": disk > 0 && free < LOW_SPACE,
                "paused": usage.is_paused(),
                "excess": excess.iter().map(|clip| clip.size).sum::<u64>(),
                "excessClips": excess.len(),
                "recycleFailed": self.recycle_failed.load(Ordering::Relaxed),
            },
            "folder": {
                "path": folder,
                "default": self.default_folder,
                "missing": settings.folder.is_some() && !is_reachable,
            },
            "settings": settings,
            "status": self.status(),
            "engineMemory": self.host.engine_memory(),
            "problem": *lock(&self.problem),
            "hiddenGame": *lock(&self.hidden_game),
            "move": progress,
            "export": self.exports.last(),
            "memory": memory,
        }))
    }
}

/// A name that no file has, with a number when it is taken.
pub fn free_path(folder: &Path, name: &str) -> PathBuf {
    let (stem, extension) = name.rsplit_once('.').unwrap_or((name, "mp4"));
    let numbered = (2..).map(|number| folder.join(format!("{stem}_{number}.{extension}")));
    let first = std::iter::once(folder.join(name));
    first.chain(numbered).find(|path| !path.exists()).unwrap_or_else(|| folder.join(name))
}

/// Creates the folder if needed, and makes sure that it accepts files.
pub fn prepare_folder(folder: &Path) -> Result<()> {
    fs::create_dir_all(folder).with_context(|| format!("creating {}", folder.display()))?;
    let probe = folder.join(format!("{PART}test"));
    fs::write(&probe, "").with_context(|| format!("writing in {}", folder.display()))?;
    fs::remove_file(&probe).with_context(|| format!("writing in {}", folder.display()))
}
