//! Keeps the library up to date: new clips, files that come and go, and the cleanup.

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{atomic::Ordering, mpsc::Receiver},
    time::{Duration, Instant, UNIX_EPOCH},
};

use anyhow::{Context, Result, ensure};
use chrono::{Local, NaiveDateTime, TimeZone};

use crate::{
    Problem, Saved,
    cleanup::choose,
    core::{Core, PART, Refusal, lock, prepare_folder},
    db::{Clip, NewClip},
    exports, moving,
    probe::probe,
};

/// Between two looks at the folders.
const ROUND: Duration = Duration::from_secs(10);

/// Bytes that clips saved during a game allow to remove once it is over.
const BUDGET: &str = "cleanup_budget";

/// The disk that each folder was last seen on.
const DISKS: &str = "disks";

pub enum Task {
    Saved(Saved),
    Failed(Problem),
    /// Compare the library with the disks, both ways.
    Refresh,
    /// Look for clips that the library does not know.
    Import,
}

pub fn run(core: &Core, tasks: &Receiver<Task>) {
    remove_parts(core);
    if let Err(error) = refresh(core).and_then(|()| import(core)) {
        log::error!("The library is not up to date: {error:#}");
    }
    let mut last_round = Instant::now();
    while !core.quitting() {
        for task in tasks.try_iter() {
            let result = match task {
                Task::Saved(saved) => add(core, &saved),
                Task::Failed(problem) => {
                    *lock(&core.problem) = Some(problem);
                    core.changed();
                    Ok(())
                }
                Task::Refresh => refresh(core).and_then(|()| import(core)),
                Task::Import => import(core),
            };
            if let Err(error) = result {
                log::error!("The library is not up to date: {error:#}");
            }
        }
        if last_round.elapsed() >= ROUND {
            last_round = Instant::now();
            // The files only matter to someone who sees them, and never during a game.
            if core.is_watched() && !core.is_playing() {
                if let Err(error) = refresh(core) {
                    log::error!("The library is not up to date: {error:#}");
                }
            } else if core.check_folders() {
                core.changed();
                core.preview_signal.notify();
            }
        }
        if let Err(error) = clean_after_saves(core) {
            log::error!("Cleanup failed: {error:#}");
        }
        if let Err(error) = recycle_deleted(core) {
            log::error!("The deleted clips stay: {error:#}");
        }
        core.library_signal.wait(ROUND);
    }
}

fn add(core: &Core, saved: &Saved) -> Result<()> {
    let id = insert(core, &saved.path, &saved.app, saved.taken_at.timestamp_millis())?;
    // The engine may have just made the folder again.
    core.check_folders();
    *lock(&core.problem) = None;
    *lock(&core.hidden_game) = saved.game_hidden.then(|| saved.app.clone());
    let clip = core.db().clip(id)?.context("the clip just added is missing")?;
    if let Err(error) = core.preview(&clip, &clip.media).make_thumbnail() {
        log::warn!("No thumbnail for {}: {error:#}", saved.path.display());
    }
    let db = core.db();
    let budget: u64 = db.recall(BUDGET)?.unwrap_or(0);
    db.remember(BUDGET, &(budget + 2 * clip.size))?;
    drop(db);
    core.changed();
    core.preview_signal.notify();
    Ok(())
}

fn insert(core: &Core, path: &Path, app: &str, taken_at: i64) -> Result<i64> {
    let media = probe(path)?;
    let size = fs::metadata(path)?.len();
    core.db().add_clip(&NewClip { path, app, taken_at, media: &media, size })
}

/// Drops from the library what the user deleted or renamed, whole folders included. A folder that
/// cannot be reached says nothing about its files.
fn refresh(core: &Core) -> Result<()> {
    let mut changed = core.check_folders();
    let _files = lock(&core.files);
    let files = core.db().files()?;
    let folders: HashSet<_> = files.iter().map(|file| file.folder.clone()).collect();
    let mut disks: HashMap<PathBuf, u32> = core.db().recall(DISKS)?.unwrap_or_default();
    let known_disks = disks.clone();
    disks.retain(|folder, _| folders.contains(folder));
    let mut deleted = HashSet::new();
    for folder in folders {
        if folder.is_dir() {
            if let Some(disk) = core.host.disk(&folder) {
                disks.insert(folder, disk);
            }
        } else if is_deleted(core, &folder, disks.get(&folder).copied()) {
            deleted.insert(folder);
        }
    }
    if disks != known_disks {
        core.db().remember(DISKS, &disks)?;
    }
    for file in files {
        // The folder is asked again after the file: its disk may have just left.
        let is_gone = deleted.contains(&file.folder)
            || (core.is_reachable(&file.folder)
                && matches!(file.path().try_exists(), Ok(false))
                && file.folder.is_dir());
        if !is_gone {
            continue;
        }
        changed = true;
        log::info!("{} is gone", file.path().display());
        let clip = core.db().clip(file.clip_id)?;
        core.db().remove_clip(file.clip_id)?;
        if let Some(clip) = clip {
            let _ = fs::remove_dir_all(core.cache.join(clip.preview()));
        }
    }
    if changed {
        core.changed();
        core.preview_signal.notify();
    }
    Ok(())
}

/// Whether a folder is no longer on its disk, which is there. An unplugged disk, or another one
/// that took its letter, must not cost the user their favorites.
fn is_deleted(core: &Core, folder: &Path, disk: Option<u32>) -> bool {
    if !matches!(folder.try_exists(), Ok(false)) {
        return false;
    }
    // A link that leads nowhere hides what it led to.
    let nearest = folder.ancestors().find(|path| path.symlink_metadata().is_ok());
    if !nearest.is_some_and(Path::is_dir) {
        return false;
    }
    // Never seen before: only the disk of the user's own folders is sure to be the same.
    let expected = disk.or_else(|| core.host.disk(&core.default_folder));
    expected.is_some() && core.host.disk(folder) == expected
}

/// Finds the clips made before the library existed, or while it could not be written, and those that
/// the user put back.
fn import(core: &Core) -> Result<()> {
    // A file on the move, or about to leave, must not look new.
    let _files = lock(&core.files);
    let leftovers = core.db().leftovers()?;
    let mut folders = vec![core.folder(), core.default_folder.clone()];
    folders.dedup();
    let mut count = 0;
    for folder in folders {
        let Ok(entries) = fs::read_dir(&folder) else { continue };
        for path in entries.filter_map(|entry| Some(entry.ok()?.path())) {
            let Some((app, taken_at)) = path.file_name().and_then(|name| name.to_str()).and_then(read_name) else {
                continue;
            };
            if core.db().has_file(&path)? || leftovers.contains(&path) || is_recent(&path) {
                continue;
            }
            match insert(core, &path, &app, taken_at) {
                Ok(_) => count += 1,
                Err(error) => log::warn!("{} is not imported: {error:#}", path.display()),
            }
        }
    }
    if count > 0 {
        log::info!("{count} clips found on the disk");
        core.changed();
        core.preview_signal.notify();
    }
    Ok(())
}

/// The engine may still be writing it, and tells when it is done.
fn is_recent(path: &Path) -> bool {
    let modified = fs::metadata(path).and_then(|data| data.modified()).unwrap_or(UNIX_EPOCH);
    modified.elapsed().is_ok_and(|age| age < Duration::from_secs(5))
}

/// Reads `YYYY-MM-DD_HH-MM-SS_application.mp4`, the names that the engine gives.
fn read_name(name: &str) -> Option<(String, i64)> {
    let name = name.strip_suffix(".mp4")?;
    let (time, app) = (name.get(..19)?, name.get(19..)?.strip_prefix('_')?);
    let time = NaiveDateTime::parse_from_str(time, "%Y-%m-%d_%H-%M-%S").ok()?;
    let time = Local.from_local_datetime(&time).earliest()?;
    // The number that tells apart two clips of the same second.
    let app = match app.rsplit_once('_') {
        Some((app, number)) if !app.is_empty() && number.len() == 1 && number.parse::<u8>().is_ok() => app,
        _ => app,
    };
    (!app.is_empty()).then(|| (app.to_owned(), time.timestamp_millis()))
}

/// What a cut left unfinished.
fn remove_parts(core: &Core) {
    let mut folders = vec![core.folder(), core.default_folder.clone()];
    folders.extend(core.db().files().unwrap_or_default().into_iter().map(|file| file.folder));
    let folders: HashSet<_> = folders.into_iter().flat_map(|folder| [folder.join(exports::FOLDER), folder]).collect();
    for entry in folders.iter().filter_map(|folder| fs::read_dir(folder).ok()).flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with(PART) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn clean_after_saves(core: &Core) -> Result<()> {
    // Never during a game.
    if core.is_playing() {
        return Ok(());
    }
    let Some(budget) = core.db().recall::<u64>(BUDGET)?.filter(|budget| *budget > 0) else { return Ok(()) };
    clean(core, Some(budget))?;
    core.db().forget(BUDGET)
}

/// Sends clips to the recycle bin until the limit is respected, or the budget spent.
pub fn clean(core: &Core, budget: Option<u64>) -> Result<()> {
    let clips = core.present(core.db().clips()?);
    let limit = core.limit(&core.settings.read(), clips.iter().map(|clip| clip.size).sum());
    let chosen = choose(&clips, limit, budget);
    if chosen.is_empty() {
        return Ok(());
    }
    let mut failed = false;
    for clip in chosen.into_iter().filter(|clip| !core.is_used(clip.id)) {
        if let Err(error) = recycle(core, clip) {
            log::error!("{} stays: {error:#}", clip.path().display());
            failed = true;
        }
    }
    core.recycle_failed.store(failed, Ordering::Relaxed);
    core.changed();
    Ok(())
}

/// Hides clips at once. Their files only go to the recycle bin once `settle` says that the user
/// will not change their mind, and once their disk is there.
pub fn delete(core: &Core, ids: &[i64]) -> Result<()> {
    let mut undoable = lock(&core.undoable);
    for id in ids {
        ensure!(core.db().clip(*id)?.is_some(), Refusal("clipMissing"));
    }
    core.db().set_deleted(ids, true)?;
    undoable.extend(ids);
    drop(undoable);
    core.changed();
    Ok(())
}

/// Brings back the clips that were just deleted.
pub fn restore(core: &Core, ids: &[i64]) -> Result<()> {
    let mut undoable = lock(&core.undoable);
    for id in ids {
        // Its file may have been deleted from Windows in the meantime.
        ensure!(undoable.contains(id) && core.db().clip(*id)?.is_some(), Refusal("clipMissing"));
    }
    core.db().set_deleted(ids, false)?;
    undoable.retain(|id| !ids.contains(id));
    drop(undoable);
    core.changed();
    Ok(())
}

/// These deletions can no longer be undone. `None`: all of them, as the interface left.
pub fn settle(core: &Core, ids: Option<&[i64]>) {
    lock(&core.undoable).retain(|id| ids.is_some_and(|ids| !ids.contains(id)));
    core.library_signal.notify();
}

/// Sends what the user deleted to the recycle bin. What cannot leave yet waits for the next round,
/// even after a restart.
fn recycle_deleted(core: &Core) -> Result<()> {
    if core.is_playing() {
        return Ok(());
    }
    let mut leaving = {
        // Read together: a clip that comes back in between must stay.
        let undoable = lock(&core.undoable);
        let mut deleted = core.db().deleted()?;
        deleted.retain(|clip| !undoable.contains(&clip.id));
        deleted
    };
    if leaving.is_empty() {
        return Ok(());
    }
    // A copy on its way to another folder would come back as a new clip.
    let moves = core.db().moves()?;
    leaving.retain(|clip| {
        core.is_reachable(&clip.folder)
            && !core.is_used(clip.id)
            && !moves.iter().any(|step| step.file.clip_id == clip.id)
    });
    for clip in &leaving {
        let result = recycle(core, clip);
        core.recycle_failed.store(result.is_err(), Ordering::Relaxed);
        if let Err(error) = result {
            log::error!("{} stays: {error:#}", clip.path().display());
            core.db().set_deleted(&[clip.id], false)?;
            core.changed();
        }
    }
    Ok(())
}

fn recycle(core: &Core, clip: &Clip) -> Result<()> {
    let _files = lock(&core.files);
    if clip.path().exists() {
        core.host.recycle(&clip.path())?;
    }
    core.db().remove_clip(clip.id)?;
    let _ = fs::remove_dir_all(core.cache.join(clip.preview()));
    log::info!("{} went to the recycle bin", clip.path().display());
    Ok(())
}

/// What the interface has to ask before the folder changes.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    folder: std::path::PathBuf,
    clips: usize,
    size: u64,
    /// Bytes missing on the new disk to move them.
    missing_space: u64,
}

/// Changes the folder of the next clips. `move_clips`: what to do with those already there, asked
/// to the user when it is `None` and there are some.
pub fn change_folder(core: &Core, folder: &Path, move_clips: Option<bool>) -> Result<Option<Question>> {
    // The root of a disk is no place for clips.
    let folder = if folder.parent().is_none() { folder.join("Rollback") } else { folder.to_owned() };
    let old = core.folder();
    if folder == old {
        return Ok(None);
    }
    prepare_folder(&folder).map_err(|error| {
        log::warn!("Folder refused: {error:#}");
        Refusal("folderNotWritable")
    })?;

    let clips: Vec<_> = core.db().clips()?.into_iter().filter(|clip| clip.folder == old).collect();
    let can_move = !clips.is_empty() && old.is_dir();
    if can_move {
        let size = clips.iter().map(|clip| clip.size).sum::<u64>();
        let missing_space = if core.host.same_disk(&old, &folder) {
            0
        } else {
            let (free, _) = core.host.space(&folder)?;
            size.saturating_add(crate::cleanup::RESERVE).saturating_sub(free)
        };
        if move_clips.is_none() {
            return Ok(Some(Question { folder, clips: clips.len(), size, missing_space }));
        }
        if move_clips == Some(true) && missing_space > 0 {
            return Err(Refusal("notEnoughSpace").into());
        }
    }
    let setting = (folder != core.default_folder).then(|| folder.clone());
    core.settings.write(&crate::settings::Change::Folder(setting), |text| core.host.check_settings(text))?;
    log::info!("Clips now go to {}", folder.display());
    if can_move && move_clips == Some(true) {
        moving::plan(core, &clips, &folder)?;
    }
    core.check_folders();
    core.changed();
    Ok(None)
}

/// Makes the previews, one clip at a time: every thumbnail first, which the gallery shows.
pub fn run_previews(core: &Core) {
    // Not tried again before a restart.
    let mut failed = HashSet::new();
    while !core.quitting() {
        let is_ready = |clip: &Clip| failed.contains(&clip.preview()) || core.preview(clip, &clip.media).is_complete();
        // The clip that the user is looking at comes first, and does not wait for the end of a game.
        let viewed = core.viewed_clip().filter(|clip| !is_ready(clip));
        let next = viewed.or_else(|| {
            let clips = if core.is_playing() { Vec::new() } else { core.db().clips().unwrap_or_default() };
            let mut waiting: Vec<_> =
                clips.into_iter().filter(|clip| !is_ready(clip) && core.is_reachable(&clip.folder)).collect();
            waiting.sort_by_key(|clip| core.preview(clip, &clip.media).has_thumbnail());
            waiting.into_iter().next()
        });
        let Some(clip) = next else {
            core.preview_signal.wait(Duration::from_secs(60));
            continue;
        };
        let preview = core.preview(&clip, &clip.media);
        let had_thumbnail = preview.has_thumbnail();
        if let Err(error) = if had_thumbnail { preview.make_rest() } else { preview.make_thumbnail() } {
            log::warn!("No preview for {}: {error:#}", clip.path().display());
            failed.insert(clip.preview());
        }
        if had_thumbnail {
            core.send("preview", &serde_json::json!(clip.id));
        } else {
            core.changed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_names_are_read() {
        let app = |name| read_name(name).map(|(app, _)| app);
        assert_eq!(app("2026-12-28_23-42-05_cs2.mp4"), Some("cs2".into()));
        assert_eq!(app("2026-12-28_23-42-05_my_game_2.mp4"), Some("my_game".into()));
        assert_eq!(app("2026-12-28_23-42-05_osu!.mp4"), Some("osu!".into()));
        for other in ["holidays.mp4", "2026-13-28_23-42-05_cs2.mp4", "2026-12-28_23-42-05_.mp4", "é.mp4", "a.txt"] {
            assert_eq!(app(other), None, "{other}");
        }
        let (_, time) = read_name("2026-12-28_23-42-05_cs2.mp4").unwrap();
        let time = Local.timestamp_millis_opt(time).unwrap();
        assert_eq!(time.format("%Y-%m-%d %H:%M:%S").to_string(), "2026-12-28 23:42:05");
    }
}
