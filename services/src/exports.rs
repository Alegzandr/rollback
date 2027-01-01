//! Files ready to post: a kept clip in what a site accepts, with both sounds mixed. The picture is only
//! encoded again when the site needs it.
//! They go in a folder of their own, belong to the user, and never enter the library.

use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant, UNIX_EPOCH},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    cleanup::RESERVE,
    core::{Core, PART, Part, Refusal, free_path, lock},
    db::Clip,
    ffmpeg::{CLIP, CPU, Encoder, every_setting, text},
    preview::finish,
    probe::Media,
};

/// Inside the folder of the clips.
pub const FOLDER: &str = "Exports";

const WIDE: f64 = 16.0 / 9.0;

/// An encoder rarely misses its target twice.
const TRIES: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Destination {
    Discord,
    YouTube,
    /// TikTok, Reels and Shorts.
    Vertical,
    X,
}

impl Destination {
    /// As in the name of the file.
    const fn name(self) -> &'static str {
        match self {
            Self::Discord => "discord",
            Self::YouTube => "youtube",
            Self::Vertical => "vertical",
            Self::X => "x",
        }
    }

    /// Seconds that a free account may post. The interface shows the same limits. Discord has none, but
    /// nothing longer is worth watching under its size.
    const fn max_length(self) -> Option<f64> {
        match self {
            Self::X => Some(140.0),
            Self::Vertical => Some(180.0),
            Self::Discord => Some(600.0),
            Self::YouTube => None,
        }
    }

    /// Bytes, a little under the limit of a free account.
    const fn max_size(self) -> Option<u64> {
        match self {
            Self::Discord => Some(19_500_000),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub clip_id: i64,
    pub destination: Destination,
    /// Show a picture narrower than 16:9 as 16:9.
    pub stretch: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Step {
    Running,
    Done,
    Failed,
    Cancelled,
}

/// What the interface shows of the last export.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Export {
    clip_id: i64,
    destination: Destination,
    state: Step,
    /// From 0 to 1.
    progress: f64,
    /// Bytes, at the end.
    size: u64,
    /// Why it failed.
    code: Option<&'static str>,
    /// Over while no interface was there to say so.
    pub unseen: bool,
    #[serde(skip)]
    path: Option<PathBuf>,
}

/// One export at a time.
#[derive(Default)]
pub struct State {
    turn: Mutex<()>,
    last: Mutex<Option<Export>>,
    cancel: AtomicBool,
}

impl State {
    pub fn last(&self) -> Option<Export> {
        lock(&self.last).clone()
    }

    fn running(&self) -> Option<i64> {
        lock(&self.last).as_ref().filter(|export| export.state == Step::Running).map(|export| export.clip_id)
    }

    pub fn uses(&self, clip: i64) -> bool {
        self.running() == Some(clip)
    }

    pub fn is_busy(&self) -> bool {
        self.running().is_some()
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Until the export in progress is over.
    pub fn wait(&self) {
        drop(lock(&self.turn));
    }

    /// The interface has told the user how the last export ended.
    pub fn seen(&self) {
        if let Some(export) = lock(&self.last).as_mut() {
            export.unseen = false;
        }
    }

    /// The file of the last export.
    pub fn path(&self) -> Option<PathBuf> {
        lock(&self.last).as_ref().and_then(|export| export.path.clone())
    }
}

/// Checks the order, then works on the side: it goes on when the interface closes. A file that was
/// already made the same way is given again, at once.
pub fn start(core: &Arc<Core>, request: Request) -> Result<()> {
    let clip = core.db().clip(request.clip_id)?.ok_or(Refusal("clipMissing"))?;
    ensure!(clip.path().exists(), Refusal("clipMissing"));
    let too_long = request.destination.max_length().is_some_and(|max| clip.media.duration > max + 0.05);
    ensure!(!too_long, Refusal("tooLong"));
    let moving = core.db().moves()?.iter().any(|step| step.file.clip_id == clip.id);
    ensure!(!moving && !core.moments.uses(clip.id), Refusal("clipBusy"));
    let known = find(core, &request, &clip).unwrap_or_else(|error| {
        log::warn!("The earlier exports are not known: {error:#}");
        None
    });
    let reused = known.is_some();
    {
        let mut last = lock(&core.exports.last);
        ensure!(last.as_ref().is_none_or(|export| export.state != Step::Running), Refusal("exportBusy"));
        let (path, size) = known.unzip();
        *last = Some(Export {
            clip_id: clip.id,
            destination: request.destination,
            state: if reused { Step::Done } else { Step::Running },
            progress: if reused { 1.0 } else { 0.0 },
            size: size.unwrap_or(0),
            code: None,
            unseen: reused && !core.is_watched(),
            path,
        });
        core.exports.cancel.store(false, Ordering::Relaxed);
    }
    update(core, |_| {});
    if reused {
        log::info!("{} was already exported for {}", clip.path().display(), request.destination.name());
        return Ok(());
    }

    let worker = Arc::clone(core);
    let started = thread::Builder::new().name("export".into()).spawn(move || {
        let core = &worker;
        let _turn = lock(&core.exports.turn);
        let start = Instant::now();
        let result = make(core, &request, &clip);
        update(core, |export| {
            export.unseen = !core.is_watched();
            match result {
                Ok(Some((path, size))) => {
                    log::info!("Exported {} in {:.1} s", path.display(), start.elapsed().as_secs_f32());
                    (export.state, export.progress) = (Step::Done, 1.0);
                    (export.path, export.size) = (Some(path), size);
                }
                Ok(None) => export.state = Step::Cancelled,
                Err(error) => {
                    log::error!("Export failed: {error:#}");
                    export.state = Step::Failed;
                    export.code = Some(error.downcast_ref::<Refusal>().map_or("exportFailed", |refusal| refusal.0));
                }
            }
        });
        // What waited for this clip.
        core.move_signal.notify();
    });
    if let Err(error) = started {
        update(core, |export| export.state = Step::Failed);
        return Err(error).context("starting a thread");
    }
    Ok(())
}

fn update(core: &Core, change: impl FnOnce(&mut Export)) {
    let mut last = lock(&core.exports.last);
    if let Some(export) = last.as_mut() {
        change(export);
        core.send("export", &json!(export));
    }
}

/// Tells whether a file is still the same, without reading it.
fn stamp(path: &Path) -> Result<String> {
    let data = fs::metadata(path)?;
    Ok(format!("{} {}", data.len(), data.modified()?.duration_since(UNIX_EPOCH)?.as_nanos()))
}

/// Everything that decides of the content of the file: the clip as it is now, and the settings, which
/// another version of Rollback may change.
fn recipe(plan: &Plan, copies: bool, clip: &Clip) -> Result<String> {
    let args = plan.arguments(&clip.media, (!copies).then_some(&CPU), "", "").join(" ");
    Ok(format!("{}\n{args}\n{}", stamp(&clip.path())?, every_setting()))
}

/// The file that this order already made, if the user left it as it was, where a new one would go.
fn find(core: &Core, request: &Request, clip: &Clip) -> Result<Option<(PathBuf, u64)>> {
    let plan = Plan::new(request, &clip.media);
    let recipe = recipe(&plan, plan.can_copy(request.destination, &clip.media, clip.size), clip)?;
    let folder = clip.folder.join(FOLDER);
    let made = core.db().exports(clip.id, &recipe)?;
    let intact =
        |(path, was): &(PathBuf, String)| path.parent() == Some(&folder) && stamp(path).is_ok_and(|now| now == *was);
    let Some((path, _)) = made.into_iter().find(intact) else { return Ok(None) };
    let size = fs::metadata(&path)?.len();
    Ok(Some((path, size)))
}

/// `None`: cancelled.
fn make(core: &Core, request: &Request, clip: &Clip) -> Result<Option<(PathBuf, u64)>> {
    let folder = clip.folder.join(FOLDER);
    fs::create_dir_all(&folder).with_context(|| format!("creating {}", folder.display()))?;
    let mut plan = Plan::new(request, &clip.media);
    let (free, _) = core.host.space(&folder)?;
    let mut copies = plan.can_copy(request.destination, &clip.media, clip.size);
    // Before the work: what is read from now on is this clip.
    let recipe = recipe(&plan, copies, clip)?;
    let expected = if copies { clip.size } else { plan.size(clip.media.duration) };
    ensure!(free >= expected.saturating_add(RESERVE), Refusal("diskFull"));

    let part = Part(folder.join(format!("{PART}export-{}.mp4", clip.id)));
    let source = clip.path();
    let mut encoder = core.ffmpeg.encoder();
    let mut size = 0;
    let too_large = |size| request.destination.max_size().is_some_and(|max| size > max);
    for _ in 0..TRIES {
        let args = plan.arguments(&clip.media, (!copies).then_some(encoder), text(&source)?, text(&part.0)?);
        let mut sent = Instant::now();
        let written = core.ffmpeg.write(&args, &core.exports.cancel, |time| {
            if sent.elapsed() >= Duration::from_millis(200) {
                sent = Instant::now();
                update(core, |export| export.progress = (time / clip.media.duration).clamp(0.0, 0.99));
            }
        });
        match written {
            Ok(true) => {}
            Ok(false) => return Ok(None),
            // A graphics card may refuse one more video, while it records for example.
            Err(error) if encoder.is_gpu() && !copies => {
                log::warn!("The graphics card failed, the processor takes over: {error:#}");
                encoder = &CPU;
                continue;
            }
            Err(error) if copies => {
                log::warn!("The picture cannot be copied: {error:#}");
                copies = false;
                continue;
            }
            Err(error) => return Err(error),
        }
        size = fs::metadata(&part.0)?.len();
        if !too_large(size) {
            break;
        }
        if copies {
            copies = false;
            continue;
        }
        plan.lighten(request.destination, size);
    }
    ensure!(size > 0 && !too_large(size), "the file stays too large: {size} bytes");
    // Windows only flushes a file open for writing.
    File::options().write(true).open(&part.0)?.sync_all()?;
    let stem = clip.name.trim_end_matches(".mp4");
    let path = free_path(&folder, &format!("{stem}_{}.mp4", request.destination.name()));
    fs::rename(&part.0, &path)?;
    // Without it, the next order only does the work again.
    if let Err(error) = stamp(&path).and_then(|stamp| core.db().add_export(clip.id, &recipe, &path, &stamp)) {
        log::warn!("This export will not be known: {error:#}");
    }
    Ok(Some((path, size)))
}

/// What the file will be.
#[derive(Clone, Debug, PartialEq)]
struct Plan {
    /// Of the picture kept from the clip, whose own pixels may not be square.
    crop: Option<(u32, u32)>,
    width: u32,
    height: u32,
    fps: f64,
    video_kbps: u32,
    audio_kbps: u32,
}

fn even(value: f64) -> u32 {
    ((value / 2.0).round() as u32 * 2).max(2)
}

/// YouTube's recommended bitrates for H.264 in SDR, by height, at 30 and 60 frames per second.
fn youtube_kbps(height: u32, fps: f64) -> u32 {
    let (at_30, at_60) = match height {
        0..=480 => (2_500, 4_000),
        481..=720 => (5_000, 7_500),
        721..=1080 => (8_000, 12_000),
        1081..=1440 => (16_000, 24_000),
        _ => (45_000, 68_000),
    };
    if fps > 31.0 { at_60 } else { at_30 }
}

impl Plan {
    fn new(request: &Request, media: &Media) -> Self {
        let own = f64::from(media.width) / f64::from(media.height);
        let shape = if request.stretch && media.is_narrow() { WIDE } else { own };
        let own_fps = media.fps.max(1.0);
        let (max_height, fps, video_kbps, audio_kbps) = match request.destination {
            // What fits decides of the size of the picture: fewer, better pixels.
            Destination::Discord => {
                let size = Destination::Discord.max_size().unwrap_or(u64::MAX);
                let total = (size as f64 * 8.0 / 1000.0 / media.duration.max(0.1)) as u32;
                let audio = if total < 1_128 { 64 } else { 128 };
                let kbps = total.saturating_sub(audio);
                let (height, fps, enough) = match kbps {
                    8_000.. => (1080, 60.0, 14_000),
                    2_500.. => (720, 60.0, 8_000),
                    1_200.. => (720, 30.0, 8_000),
                    500.. => (480, 30.0, 8_000),
                    _ => (360, 30.0, 8_000),
                };
                (height, fps, kbps.clamp(40, enough), audio)
            }
            Destination::YouTube => {
                let fps = own_fps.min(60.0);
                (media.height, fps, youtube_kbps(media.height, fps), 384)
            }
            Destination::X => (720, 60.0, 8_000, 128),
            Destination::Vertical => (1920, 60.0, 12_000, 192),
        };
        let fps = own_fps.min(fps);
        if request.destination == Destination::Vertical {
            // The middle, where the game looks, at full height.
            let part = (9.0 / 16.0 / shape).min(1.0);
            let width = even(f64::from(media.width) * part).min(media.width & !1);
            let crop = Some((width, media.height & !1));
            return Self { crop, width: 1080, height: 1920, fps, video_kbps, audio_kbps };
        }
        // Never larger than the clip.
        let height = media.height.min(max_height);
        let (width, height) = (even(f64::from(height) * shape), even(height.into()));
        Self { crop: None, width, height, fps, video_kbps, audio_kbps }
    }

    /// Bytes, estimated.
    fn size(&self, length: f64) -> u64 {
        (f64::from(self.video_kbps + self.audio_kbps) * 1000.0 / 8.0 * length) as u64
    }

    /// Whether the site takes the picture of the clip as it is: nothing is lost, and it is instant.
    fn can_copy(&self, destination: Destination, media: &Media, size: u64) -> bool {
        // The file may say to stretch a narrow picture, or not.
        let same = !media.hdr && !media.is_narrow() && media.fps <= self.fps + 0.1;
        let known = |codecs: &[&str]| codecs.contains(&media.codec.as_str());
        match destination {
            // It encodes everything again: the better its source, the better the video.
            Destination::YouTube => same && known(&["av1", "hevc", "h264"]),
            // Phones and browsers all play H.264 only.
            Destination::Discord => same && known(&["h264"]) && destination.max_size().is_some_and(|max| size <= max),
            Destination::Vertical | Destination::X => false,
        }
    }

    /// The encoder went over the limit of the destination.
    fn lighten(&mut self, destination: Destination, size: u64) {
        let ratio = destination.max_size().map_or(1.0, |max| max as f64 / size as f64 * 0.95);
        self.video_kbps = ((f64::from(self.video_kbps) * ratio) as u32).max(20);
    }

    fn picture(&self, media: &Media) -> String {
        let mut filter = String::from("[0:v:0]");
        if media.fps > self.fps + 0.1 {
            filter += &format!("fps={},", self.fps);
        }
        if let Some((width, height)) = self.crop {
            filter += &format!("crop={width}:{height},");
        }
        filter + &format!("scale={}:{}:flags=bicubic,setsar=1,{}[v]", self.width, self.height, finish(media))
    }

    /// Without an encoder, the picture of the clip is copied.
    fn arguments(&self, media: &Media, encoder: Option<&Encoder>, input: &str, output: &str) -> Vec<String> {
        let mut args: Vec<String> = Vec::new();
        let mut add = |list: &[&str]| args.extend(list.iter().map(|arg| (*arg).to_owned()));
        add(encoder.map_or(&[], Encoder::decoding));
        add(&CLIP);
        add(&[input]);
        let filters: Vec<String> =
            encoder.map(|_| self.picture(media)).into_iter().chain(sound(media).map(Into::into)).collect();
        if !filters.is_empty() {
            add(&["-filter_complex", &filters.join(";")]);
        }
        if let Some(encoder) = encoder {
            add(&["-map", "[v]"]);
            add(&encoder.arguments());
            let rate = self.video_kbps;
            let (max, buffer) = (format!("{}k", rate * 3 / 2), format!("{}k", rate * 2));
            add(&["-b:v", &format!("{rate}k"), "-maxrate", &max, "-bufsize", &buffer]);
            add(&["-g", &(self.fps * 2.0).round().to_string(), "-profile:v", "high"]);
            add(&["-color_primaries", "bt709", "-color_trc", "bt709", "-colorspace", "bt709", "-color_range", "tv"]);
        } else {
            add(&["-map", "0:v:0", "-c:v", "copy"]);
            if media.codec == "hevc" {
                // The name Apple's players expect.
                add(&["-tag:v", "hvc1"]);
            }
        }
        if media.audio_tracks > 0 {
            add(&["-map", "[a]", "-c:a", "aac", "-b:a", &format!("{}k", self.audio_kbps), "-ar", "48000"]);
        }
        add(&["-map_metadata", "-1", "-movflags", "+faststart", "-f", "mp4", "-y", output]);
        args
    }
}

fn sound(media: &Media) -> Option<&'static str> {
    match media.audio_tracks {
        0 => None,
        1 => Some("[0:a:0]anull[a]"),
        // Most players only play the first track: the voice goes with the game. The microphone is in
        // mono, at full volume on both sides. The limiter only acts when the sum would clip.
        _ => Some(
            "[0:a:0]aformat=channel_layouts=stereo[pc];[0:a:1]pan=stereo|c0=c0|c1=c0[mic];\
             [pc][mic]amix=inputs=2:normalize=0:duration=longest,alimiter=limit=0.97:level=0[a]",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(width: u32, height: u32, fps: f64, duration: f64) -> Media {
        Media { duration, width, height, fps, audio_tracks: 2, ..Media::default() }
    }

    fn plan(destination: Destination, media: &Media) -> Plan {
        Plan::new(&Request { clip_id: 1, destination, stretch: true }, media)
    }

    fn picture(destination: Destination, media: &Media) -> (u32, u32, f64) {
        let plan = plan(destination, media);
        (plan.width, plan.height, plan.fps)
    }

    #[test]
    fn discord_lowers_the_picture_until_it_fits() {
        let discord = |length| picture(Destination::Discord, &clip(2560, 1440, 120.0, length));
        assert_eq!(discord(10.0), (1920, 1080, 60.0));
        assert_eq!(discord(30.0), (1280, 720, 60.0));
        assert_eq!(discord(90.0), (1280, 720, 30.0));
        assert_eq!(discord(200.0), (854, 480, 30.0));
        assert_eq!(discord(300.0), (640, 360, 30.0));
        for length in [1.0, 30.0, 300.0, 600.0] {
            assert!(plan(Destination::Discord, &clip(2560, 1440, 120.0, length)).size(length) < 20_000_000);
        }
    }

    #[test]
    fn a_picture_is_never_enlarged() {
        let media = clip(1280, 720, 30.0, 10.0);
        assert_eq!(picture(Destination::Discord, &media), (1280, 720, 30.0));
        assert_eq!(picture(Destination::YouTube, &media), (1280, 720, 30.0));
        assert_eq!(picture(Destination::X, &clip(1920, 1080, 82.5, 10.0)), (1280, 720, 60.0));
    }

    #[test]
    fn narrow_clips_are_stretched_and_wide_ones_never() {
        let narrow = clip(1920, 1200, 60.0, 10.0);
        assert_eq!(picture(Destination::YouTube, &narrow), (2134, 1200, 60.0));
        let own = Request { clip_id: 1, destination: Destination::YouTube, stretch: false };
        assert_eq!(Plan::new(&own, &narrow).width, 1920);
        assert_eq!(picture(Destination::YouTube, &clip(3440, 1440, 60.0, 10.0)), (3440, 1440, 60.0));
    }

    #[test]
    fn a_picture_is_only_encoded_again_for_a_reason() {
        let copies = |destination, size, change: &dyn Fn(&mut Media)| {
            let mut media = Media { codec: "h264".into(), ..clip(1920, 1080, 60.0, 10.0) };
            change(&mut media);
            let plan = plan(destination, &media);
            plan.can_copy(destination, &media, size)
        };
        let (light, heavy) = (15_000_000, 80_000_000);
        assert!(copies(Destination::YouTube, heavy, &|_| {}));
        assert!(copies(Destination::YouTube, heavy, &|media| media.codec = "av1".into()));
        assert!(!copies(Destination::YouTube, heavy, &|media| media.hdr = true));
        assert!(!copies(Destination::YouTube, heavy, &|media| media.width = 1440));
        assert!(!copies(Destination::YouTube, heavy, &|media| media.fps = 120.0));
        assert!(copies(Destination::Discord, light, &|_| {}));
        assert!(!copies(Destination::Discord, heavy, &|_| {}));
        assert!(!copies(Destination::Discord, light, &|media| media.codec = "av1".into()));
        assert!(!copies(Destination::X, light, &|_| {}));
    }

    #[test]
    fn a_vertical_clip_keeps_the_middle() {
        let crop = |media: &Media| plan(Destination::Vertical, media).crop;
        assert_eq!(crop(&clip(1920, 1080, 60.0, 10.0)), Some((608, 1080)));
        assert_eq!(crop(&clip(3440, 1440, 60.0, 10.0)), Some((810, 1440)));
        // Stretched to 16:9 first: fewer of its own pixels make the same width.
        assert_eq!(crop(&clip(1440, 1080, 60.0, 10.0)), Some((456, 1080)));
    }
}
