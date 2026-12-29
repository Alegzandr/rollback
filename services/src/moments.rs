//! What the user keeps of a recording: a copy without a new encoding, as good and nearly instant.

use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    sync::Mutex,
    time::Instant,
};

use anyhow::{Context, Result, ensure};
use serde::Deserialize;

use crate::{
    cleanup::RESERVE,
    core::{Core, PART, Refusal, free_path, lock},
    db::Clip,
    ffmpeg::text,
    probe::{Media, probe},
};

/// The part of a clip that goes to another program, inside the folder of the previews.
const COPY: &str = "copy.mp4";

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub clip_id: i64,
    /// Seconds from the start of the clip.
    pub start: f64,
    pub end: f64,
    /// Show a picture narrower than 16:9 as 16:9.
    pub stretch: bool,
}

impl Request {
    fn check(&self, media: &Media) -> Result<()> {
        ensure!(self.start >= 0.0 && self.end <= media.duration + 1.0, "the selection is outside the clip");
        ensure!(self.end - self.start >= 0.1, "the selection is too short");
        Ok(())
    }

    /// With what the interface may lose by rounding.
    fn is_whole(&self, media: &Media) -> bool {
        self.start < 0.01 && self.end > media.duration - 0.05
    }
}

/// One cut at a time, and the clip it reads.
#[derive(Default)]
pub struct State {
    turn: Mutex<()>,
    clip: Mutex<Option<i64>>,
}

impl State {
    pub fn uses(&self, clip: i64) -> bool {
        *lock(&self.clip) == Some(clip)
    }

    pub fn is_busy(&self) -> bool {
        lock(&self.clip).is_some()
    }

    /// Until the cut in progress is over.
    pub fn wait(&self) {
        drop(lock(&self.turn));
    }
}

/// Keeps the files of a clip where they are, as long as it lives.
struct Hold<'a>(&'a Core);

impl<'a> Hold<'a> {
    fn new(core: &'a Core, clip: i64) -> Self {
        *lock(&core.moments.clip) = Some(clip);
        Self(core)
    }
}

impl Drop for Hold<'_> {
    fn drop(&mut self) {
        *lock(&self.0.moments.clip) = None;
        self.0.move_signal.notify();
    }
}

fn find(core: &Core, request: &Request) -> Result<Clip> {
    let clip = core.db().clip(request.clip_id)?.ok_or(Refusal("clipMissing"))?;
    ensure!(clip.path().exists(), Refusal("clipMissing"));
    request.check(&clip.media)?;
    Ok(clip)
}

/// The moment takes the place of the recording, which goes to the recycle bin. Returns its size.
pub fn keep(core: &Core, request: &Request) -> Result<u64> {
    let start = Instant::now();
    let _turn = lock(&core.moments.turn);
    let _hold = Hold::new(core, request.clip_id);
    let clip = find(core, request)?;
    // Its file is about to change place.
    ensure!(!core.db().moves()?.iter().any(|step| step.file.clip_id == clip.id), Refusal("clipBusy"));
    let size = if request.is_whole(&clip.media) {
        // Nothing to cut: the recording is as long as it should be.
        core.db().set_adjusted(clip.id, clip.media.duration, clip.size)?;
        let _ = fs::remove_dir_all(core.cache.join(clip.preview()));
        clip.size
    } else {
        // Next to the clip, on the same disk.
        let part = Part(clip.folder.join(format!("{PART}moment-{}.mp4", clip.id)));
        let size = cut(core, request, &clip, &part.0)?;
        replace(core, &clip, &part.0, size)?;
        size
    };
    log::info!("Kept a moment of {} in {:.1} s", clip.path().display(), start.elapsed().as_secs_f32());
    core.changed();
    core.preview_signal.notify();
    Ok(size)
}

/// The moment as a file of its own, for another program. The clip does not change.
pub fn copy(core: &Core, request: &Request) -> Result<PathBuf> {
    let _turn = lock(&core.moments.turn);
    let _hold = Hold::new(core, request.clip_id);
    let clip = find(core, request)?;
    let path = core.cache.join(COPY);
    // The one before may still be read by the other program.
    let _ = fs::remove_file(&path);
    let path = free_path(&core.cache, COPY);
    cut(core, request, &clip, &path).inspect_err(|_| drop(fs::remove_file(&path)))?;
    Ok(path)
}

/// Copies that the last run left.
pub fn remove_copies(core: &Core) {
    for entry in fs::read_dir(&core.cache).into_iter().flatten().flatten() {
        if entry.path().extension().is_some_and(|extension| extension == "mp4") {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn cut(core: &Core, request: &Request, clip: &Clip, output: &Path) -> Result<u64> {
    let length = request.end - request.start;
    let folder = output.parent().context("a file without a folder")?;
    let (free, _) = core.host.space(folder)?;
    let expected = (clip.size as f64 * (length / clip.media.duration.max(length))) as u64;
    ensure!(free >= expected.saturating_add(RESERVE), Refusal("diskFull"));

    // To the microsecond: a hair before a key frame would mean the one before. A copy can only
    // begin at a key frame: the interface only offers those.
    let (start, length) = (format!("{:.6}", request.start), format!("{length:.6}"));
    let source = clip.path();
    let mut args = vec!["-seek_timestamp", "1", "-ss", &start, "-t", &length, "-i", text(&source)?];
    args.extend(["-map", "0:v:0", "-map", "0:a?", "-c", "copy", "-map_metadata", "0"]);
    if request.stretch && clip.media.is_narrow() {
        args.extend(["-aspect:v", "16:9"]);
    }
    if clip.media.codec == "hevc" {
        // The name Apple's players expect.
        args.extend(["-tag:v", "hvc1"]);
    }
    args.extend(["-movflags", "+faststart", "-f", "mp4", "-y", text(output)?]);
    core.ffmpeg.read(&args)?;
    // Windows only flushes a file open for writing.
    let file = File::options().write(true).open(output)?;
    file.sync_all()?;
    Ok(file.metadata()?.len())
}

/// Whenever the power goes out, one of the two files is in the folder of the clips, under a name
/// that the library imports.
fn replace(core: &Core, clip: &Clip, moment: &Path, size: u64) -> Result<()> {
    let duration = probe(moment)?.duration;
    let _files = lock(&core.files);
    let waiting = free_path(&clip.folder, &clip.name);
    fs::rename(moment, &waiting)?;
    if let Err(error) = core.host.recycle(&clip.path()) {
        let _ = fs::remove_file(&waiting);
        return Err(error.context(Refusal("recycleFailed")));
    }
    fs::rename(&waiting, clip.path())?;
    core.db().set_adjusted(clip.id, duration, size)?;
    let _ = fs::remove_dir_all(core.cache.join(clip.preview()));
    let clip = core.db().clip(clip.id)?.context("the clip just adjusted is missing")?;
    if let Err(error) = core.preview(&clip, &clip.media).make_thumbnail() {
        log::warn!("No thumbnail for {}: {error:#}", clip.path().display());
    }
    Ok(())
}

/// Deleted if it is still there at the end.
struct Part(PathBuf);

impl Drop for Part {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
