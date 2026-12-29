//! The queue of exports. They go on when the interface closes. Moments have their own: cutting one
//! takes a second, and must not wait for an encoder.

use std::{
    collections::VecDeque,
    fs::{self, File},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use serde::Serialize;
use serde_json::json;

use crate::{
    cleanup::RESERVE,
    core::{Core, EXPORTS, PART, Refusal, free_path, lock},
    export::{Destination, Request, arguments, plan},
    ffmpeg::Encoder,
};

/// Finished exports that the interface can still ask about.
const HISTORY: usize = 10;

/// An encoder rarely misses its target twice.
const TRIES: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    Waiting,
    Running,
    Done,
    Failed,
    Cancelled,
}

impl State {
    fn is_over(self) -> bool {
        !matches!(self, Self::Waiting | Self::Running)
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Export {
    id: u64,
    clip_id: i64,
    destination: Destination,
    state: State,
    /// From 0 to 1.
    progress: f64,
    path: Option<PathBuf>,
    size: u64,
    /// Why it failed.
    code: Option<&'static str>,
    #[serde(skip)]
    request: Request,
    #[serde(skip)]
    cancel: Arc<AtomicBool>,
}

#[derive(Default)]
pub struct Exports {
    list: Mutex<(u64, VecDeque<Export>)>,
    pub signal: crate::core::Signal,
    pub moment_signal: crate::core::Signal,
}

impl Exports {
    pub fn list(&self) -> Vec<Export> {
        lock(&self.list).1.iter().cloned().collect()
    }

    pub fn uses(&self, clip: i64) -> bool {
        lock(&self.list).1.iter().any(|export| export.clip_id == clip && !export.state.is_over())
    }

    pub fn is_busy(&self) -> bool {
        lock(&self.list).1.iter().any(|export| !export.state.is_over())
    }

    fn add(&self, request: Request) -> u64 {
        let mut list = lock(&self.list);
        list.0 += 1;
        let id = list.0;
        list.1.push_back(Export {
            id,
            clip_id: request.clip_id,
            destination: request.destination,
            state: State::Waiting,
            progress: 0.0,
            path: None,
            size: 0,
            code: None,
            request,
            cancel: Arc::default(),
        });
        while list.1.len() > HISTORY && list.1.front().is_some_and(|export| export.state.is_over()) {
            list.1.pop_front();
        }
        id
    }

    pub fn cancel(&self, id: u64) {
        for export in &mut lock(&self.list).1 {
            if export.id == id && !export.state.is_over() {
                export.cancel.store(true, Ordering::Relaxed);
                if export.state == State::Waiting {
                    export.state = State::Cancelled;
                }
            }
        }
    }

    pub fn cancel_all(&self) {
        let ids: Vec<_> = self.list().iter().map(|export| export.id).collect();
        ids.into_iter().for_each(|id| self.cancel(id));
    }

    fn next(&self, moments: bool) -> Option<Export> {
        let mut list = lock(&self.list);
        let export = list
            .1
            .iter_mut()
            .find(|export| export.state == State::Waiting && (export.destination == Destination::Moment) == moments)?;
        export.state = State::Running;
        Some(export.clone())
    }
}

/// Checks an order, and queues it.
pub fn start(core: &Core, request: Request) -> Result<u64> {
    let clip = core.db().clip(request.clip_id)?.ok_or(Refusal("clipMissing"))?;
    if !core.is_reachable(&clip.folder) {
        return Err(Refusal("clipMissing").into());
    }
    request.check(&clip.media)?;
    if plan(&request, &clip.media, clip.own_size).too_long {
        return Err(Refusal("tooLong").into());
    }
    let id = core.exports.add(request);
    core.exports.signal.notify();
    core.exports.moment_signal.notify();
    core.send("exports", &json!(core.exports.list()));
    Ok(id)
}

pub fn run(core: &Core, moments: bool) {
    let signal = if moments { &core.exports.moment_signal } else { &core.exports.signal };
    while !core.quitting() {
        let Some(export) = core.exports.next(moments) else {
            signal.wait(Duration::from_secs(60));
            continue;
        };
        core.send("exports", &json!(core.exports.list()));
        let start = Instant::now();
        let result = make(core, &export);
        update(core, export.id, |export| match &result {
            Ok(Some((path, size))) => {
                log::info!("Exported {} in {:.1} s", path.display(), start.elapsed().as_secs_f32());
                (export.state, export.progress) = (State::Done, 1.0);
                (export.path, export.size) = (Some(path.clone()), *size);
            }
            Ok(None) => export.state = State::Cancelled,
            Err(error) => {
                log::error!("Export failed: {error:#}");
                export.state = State::Failed;
                export.code = Some(error.downcast_ref::<Refusal>().map_or("exportFailed", |refusal| refusal.0));
            }
        });
        core.changed();
        core.preview_signal.notify();
        // What waited for this clip.
        core.move_signal.notify();
    }
}

fn update(core: &Core, id: u64, change: impl FnOnce(&mut Export)) {
    if let Some(export) = lock(&core.exports.list).1.iter_mut().find(|export| export.id == id) {
        change(export);
    }
    core.send("exports", &json!(core.exports.list()));
}

/// `None`: cancelled.
fn make(core: &Core, export: &Export) -> Result<Option<(PathBuf, u64)>> {
    let request = &export.request;
    let is_moment = request.destination == Destination::Moment;
    let clip = core.db().clip(request.clip_id)?.ok_or(Refusal("clipMissing"))?;
    ensure!(clip.path().exists(), Refusal("clipMissing"));
    let folder = clip.folder.join(EXPORTS);
    fs::create_dir_all(&folder).with_context(|| format!("creating {}", folder.display()))?;

    let mut plan = plan(request, &clip.media, clip.own_size);
    let (free, _) = core.host.space(&folder)?;
    ensure!(free >= plan.size.saturating_add(RESERVE), Refusal("diskFull"));

    let part = Part(folder.join(format!("{PART}export-{}.mp4", export.id)));
    let length = request.end - request.start;
    let mut size = 0;
    // Finding which encoder works takes a while, and a copy needs none.
    let encoder = if is_moment { Encoder::Cpu } else { core.ffmpeg.encoder() };
    for _ in 0..TRIES {
        let args = arguments(request, &clip.media, &plan, encoder, &clip.path(), &part.0)?;
        let mut sent = Instant::now();
        let finished = core.ffmpeg.write(&args, &export.cancel, |time| {
            if sent.elapsed() >= Duration::from_millis(200) {
                sent = Instant::now();
                update(core, export.id, |export| export.progress = (time / length).clamp(0.0, 0.99));
            }
        })?;
        if !finished {
            return Ok(None);
        }
        size = fs::metadata(&part.0)?.len();
        match plan.lighter(request.destination, size) {
            Some(lighter) => plan = lighter,
            None => break,
        }
    }
    ensure!(plan.lighter(request.destination, size).is_none(), "the file stays too large: {size} bytes");
    // Windows only flushes a file open for writing.
    File::options().write(true).open(&part.0)?.sync_all()?;

    let stem = clip.name.trim_end_matches(".mp4");
    let _files = lock(&core.files);
    if is_moment {
        forget_moments(core, clip.id);
    }
    let path = free_path(&folder, &format!("{stem}_{}.mp4", request.destination.name()));
    fs::rename(&part.0, &path)?;
    core.db().add_export(
        clip.id,
        request.destination.name(),
        &path,
        size,
        is_moment.then_some((request.start, request.end)),
    )?;
    Ok(Some((path, size)))
}

/// A clip has one moment: the one before goes to the recycle bin. If it is open somewhere, it stays
/// in the library with the clip, and the new one counts.
fn forget_moments(core: &Core, clip: i64) {
    let files = core.db().files_of(clip).unwrap_or_default();
    for file in files.iter().filter(|file| file.destination.as_deref() == Some(Destination::Moment.name())) {
        let path = file.path();
        let recycled = if path.exists() { core.host.recycle(&path) } else { Ok(()) };
        if let Err(error) = recycled.and_then(|()| core.db().remove_file(file.id)) {
            log::warn!("{} stays: {error:#}", path.display());
        }
    }
}

/// Deleted if it is still there at the end.
struct Part(PathBuf);

impl Drop for Part {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
