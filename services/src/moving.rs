//! Moves clips to another folder, without ever putting one at risk: at any time, each file exists
//! in full in at least one of the two folders.

use std::{
    collections::HashSet,
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
    thread,
    time::Duration,
};

use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;

use crate::{
    cleanup::RESERVE,
    core::{Core, EXPORTS, PART, free_path, lock},
    db::{Clip, Db, Move},
};

const BLOCK: usize = 1024 * 1024;

/// Before looking again at what could not be done.
const RETRY: Duration = Duration::from_secs(5);

/// Kept in memory only: after a restart, the count starts from what is left.
#[derive(Default)]
pub struct State(Mutex<Counts>);

#[derive(Default)]
struct Counts {
    clips: usize,
    failed: HashSet<i64>,
    /// The last move ended, and the interface has to say so.
    over: bool,
    stopped: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    clips: usize,
    done: usize,
    failed: usize,
    over: bool,
    stopped: bool,
}

impl State {
    /// `None`: nothing moved recently.
    pub fn progress(&self, db: &Db) -> Result<Option<Progress>> {
        let left = count_clips(&db.moves()?);
        let mut counts = lock(&self.0);
        if left == 0 && !counts.over {
            return Ok(None);
        }
        counts.clips = counts.clips.max(left);
        let failed = counts.failed.len();
        let done = counts.clips.saturating_sub(left + failed);
        Ok(Some(Progress { clips: counts.clips, done, failed, over: counts.over, stopped: counts.stopped }))
    }

    /// The interface told the user.
    pub fn acknowledge(&self) {
        let mut counts = lock(&self.0);
        if counts.over {
            *counts = Counts::default();
        }
    }
}

fn count_clips(moves: &[Move]) -> usize {
    moves.iter().map(|step| step.file.clip_id).collect::<HashSet<_>>().len()
}

/// Asks for these clips to go to `folder`, exports included.
pub fn plan(core: &Core, clips: &[Clip], folder: &Path) -> Result<()> {
    let mut moves = Vec::new();
    for clip in clips {
        for file in core.db().files_of(clip.id)? {
            let to = if file.destination.is_some() { folder.join(EXPORTS) } else { folder.to_owned() };
            moves.push((file.id, to));
        }
    }
    *lock(&core.moving.0) = Counts { clips: clips.len(), ..Counts::default() };
    core.db().plan_moves(&moves)?;
    core.move_signal.notify();
    Ok(())
}

/// Final: moved clips stay in the new folder, the others in the old one.
pub fn stop(core: &Core) -> Result<()> {
    let mut counts = lock(&core.moving.0);
    core.db().drop_moves()?;
    (counts.over, counts.stopped) = (true, true);
    drop(counts);
    core.move_signal.notify();
    core.changed();
    Ok(())
}

pub fn run(core: &Core) {
    while !core.quitting() {
        remove_leftovers(core);
        let step = next(core);
        match step {
            Ok(None) => core.move_signal.wait(Duration::from_secs(60)),
            // A game never shares the disk with a move.
            Ok(Some(_)) if core.is_playing() => core.move_signal.wait(RETRY),
            Ok(Some(step)) if core.is_used(step.file.clip_id) => core.move_signal.wait(RETRY),
            Ok(Some(step)) => {
                let result = move_file(core, &step);
                let ended = finish(core, &step, result);
                if let Err(error) = ended {
                    log::error!("The library cannot be updated: {error:#}");
                    core.move_signal.wait(RETRY);
                }
            }
            Err(error) => {
                log::error!("The library cannot be read: {error:#}");
                core.move_signal.wait(RETRY);
            }
        }
    }
}

/// The first file whose clip is free, or the first of all when none is.
fn next(core: &Core) -> Result<Option<Move>> {
    let moves = core.db().moves()?;
    let free = moves.iter().position(|step| !core.is_used(step.file.clip_id)).unwrap_or(0);
    Ok(moves.into_iter().nth(free))
}

fn finish(core: &Core, step: &Move, result: Result<bool>) -> Result<()> {
    if let Err(error) = &result {
        let path = step.file.path();
        // An unplugged disk may come back: the move waits.
        if !step.file.folder.is_dir() || !step.folder.ancestors().last().is_some_and(Path::exists) {
            log::debug!("{} waits for its disk: {error:#}", path.display());
            core.move_signal.wait(RETRY);
            return Ok(());
        }
        log::warn!("{} stays where it is: {error:#}", path.display());
        lock(&core.moving.0).failed.insert(step.file.clip_id);
        core.db().drop_move(step.file.id)?;
    }
    if core.db().moves()?.is_empty() {
        let mut counts = lock(&core.moving.0);
        if !counts.over {
            log::info!("Every clip was moved, {} failed", counts.failed.len());
            counts.over = true;
        }
    }
    core.changed();
    Ok(())
}

/// `false`: interrupted, to do again.
fn move_file(core: &Core, step: &Move) -> Result<bool> {
    let from = step.file.path();
    fs::create_dir_all(&step.folder).with_context(|| format!("creating {}", step.folder.display()))?;
    let part = step.folder.join(format!("{PART}move-{}", step.file.id));
    let _ = fs::remove_file(&part);

    // A copy may have been finished just before a cut.
    if let Some(done) = step.name.as_ref().map(|name| step.folder.join(name))
        && done.exists()
        && from.exists()
        && same_content(core, &from, &done)?.unwrap_or(false)
    {
        let _files = lock(&core.files);
        core.db().finish_move(&step.file, &done, true)?;
        return Ok(true);
    }

    {
        let _files = lock(&core.files);
        let to = free_path(&step.folder, &step.file.name);
        match fs::rename(&from, &to) {
            Ok(()) => {
                core.db().finish_move(&step.file, &to, false)?;
                return Ok(true);
            }
            Err(error) if error.kind() == std::io::ErrorKind::CrossesDevices => {}
            Err(error) => return Err(error).with_context(|| format!("moving {}", from.display())),
        }
    }

    let (free, _) = core.host.space(&step.folder)?;
    ensure!(free >= step.file.size.saturating_add(RESERVE), "not enough space in {}", step.folder.display());
    if !copy(core, step, &from, &part)? {
        let _ = fs::remove_file(&part);
        return Ok(false);
    }
    let checked = same_content(core, &from, &part);
    if !matches!(checked, Ok(Some(true))) {
        let _ = fs::remove_file(&part);
        match checked? {
            None => return Ok(false),
            _ => bail!("the copy is different from the original"),
        }
    }
    let _files = lock(&core.files);
    let to = free_path(&step.folder, &step.file.name);
    let name = to.file_name().and_then(|name| name.to_str()).context("a file without a name")?;
    core.db().name_move(step.file.id, name)?;
    fs::rename(&part, &to)?;
    core.db().finish_move(&step.file, &to, true)?;
    Ok(true)
}

/// Waits while a game is in front. `false`: the move was stopped.
fn may_go_on(core: &Core, file: i64) -> Result<bool> {
    while core.is_playing() && !core.quitting() {
        thread::sleep(Duration::from_millis(500));
    }
    Ok(!core.quitting() && core.db().moves()?.iter().any(|step| step.file.id == file))
}

/// Blocks between two looks at the game and the "Stop" button.
const BLOCKS_PER_CHECK: usize = 32;

fn copy(core: &Core, step: &Move, from: &Path, to: &Path) -> Result<bool> {
    let mut source = File::open(from).with_context(|| format!("opening {}", from.display()))?;
    let mut target = File::create(to).with_context(|| format!("creating {}", to.display()))?;
    let mut block = vec![0; BLOCK];
    for count in 0.. {
        if count % BLOCKS_PER_CHECK == 0 && !may_go_on(core, step.file.id)? {
            return Ok(false);
        }
        let read = source.read(&mut block)?;
        if read == 0 {
            break;
        }
        target.write_all(&block[..read])?;
    }
    target.sync_all()?;
    Ok(true)
}

/// `None`: interrupted.
fn same_content(core: &Core, a: &Path, b: &Path) -> Result<Option<bool>> {
    let (mut a, mut b) = (File::open(a)?, File::open(b)?);
    let mut left = a.metadata()?.len();
    if b.metadata()?.len() != left {
        return Ok(Some(false));
    }
    let (mut block_a, mut block_b) = (vec![0; BLOCK], vec![0; BLOCK]);
    let mut count = 0;
    while left > 0 {
        if count % BLOCKS_PER_CHECK == 0 {
            while core.is_playing() && !core.quitting() {
                thread::sleep(Duration::from_millis(500));
            }
            if core.quitting() {
                return Ok(None);
            }
        }
        count += 1;
        let size = left.min(BLOCK as u64) as usize;
        a.read_exact(&mut block_a[..size])?;
        b.read_exact(&mut block_b[..size])?;
        if block_a[..size] != block_b[..size] {
            return Ok(Some(false));
        }
        left -= size as u64;
    }
    Ok(Some(true))
}

/// Originals whose copy was checked. One that is still open somewhere is deleted later.
fn remove_leftovers(core: &Core) {
    let leftovers: Vec<PathBuf> = core.db().leftovers().unwrap_or_default();
    for path in leftovers {
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                // Its disk may only be unplugged.
                if !path.parent().is_some_and(Path::is_dir) {
                    continue;
                }
            }
            Err(error) => {
                log::debug!("{} is deleted later: {error}", path.display());
                continue;
            }
        }
        if let Err(error) = core.db().drop_leftover(&path) {
            log::warn!("{error:#}");
        }
    }
}
