//! The only module that touches libobs, so that it can be replaced.

use std::{
    ffi::{CStr, CString, c_char, c_void},
    path::{Path, PathBuf},
    ptr, slice,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow, bail, ensure};
use libobs_bootstrapper::{ObsBootstrapper, ObsBootstrapperOptions, ObsBootstrapperResult};
use libobs_simple::sources::windows::{
    GameCaptureSource, GameCaptureSourceBuilder, MonitorCaptureSourceBuilder, ObsDisplayCaptureMethod,
    ObsGameCaptureMode, ObsHookRate, ObsWindowPriority,
};
use libobs_wrapper::{
    context::ObsContext,
    data::{
        ObsDataSetters,
        audio::{AudioEncoderSlot, AudioMixIndex, AudioMixMask, ObsAudioInfo},
        object::ObsObjectTrait,
        output::{ObsOutputComposition, ObsOutputRef, ObsOutputTrait},
        video::{ObsVideoInfo, ObsVideoInfoBuilder},
    },
    enums::{
        ObsBoundsType, ObsColorspace, ObsSamplesPerSecond, ObsScaleType, ObsSpeakerLayout, ObsVideoFormat,
        ObsVideoRange,
    },
    logger::FileLogger,
    run_with_obs,
    runtime::ObsRuntime,
    scenes::{ObsSceneItemRef, ObsSceneRef, ObsTransformInfoBuilder, SceneItemTrait},
    sources::{ObsSourceAudioExt, ObsSourceBuilder, ObsSourceRef, ObsSourceTrait},
    sys,
    unsafe_send::SmartPointerSendable,
    utils::{ObsPath, StartupInfo},
};

use crate::{
    audio::{self, Kind},
    encoders::{Codec, Encoder, candidates, max_kbps},
    exclusions::is_excluded,
    exclusive::Detector,
    frozen::{Doubt, Step},
    gauge::{Gauge, Packet},
    mp4, muxer,
    picture::{Picture, Watcher},
    rate::Rate,
    spool::{self, Spool},
    system::{self, App, Screen},
};

/// OBS sends its hook once, then looks after 4 seconds, at the slow rate asked for here, whether
/// the game loaded it. If not, it sends it again, forever. A game or its anti-cheat that refused
/// it once must not be asked again, so Rollback looks just before.
///
/// Once the hook is in, trying again only signals it. OBS then has to be quick: at the slow rate,
/// the end of its helper, around 4 seconds too, could undo a capture that was about to work.
const HOOK_LOADED_AFTER: Duration = Duration::from_millis(3500);

/// The hook is in, but gives no picture.
const HOOK_TIMEOUT: Duration = Duration::from_secs(10);

const STOP_TIMEOUT: Duration = Duration::from_secs(5);

/// Writing starts with the next encoded frame. An encoder on a busy processor can be several seconds
/// behind the screen: a clip that comes late is better than none.
const SAVE_START_TIMEOUT: Duration = Duration::from_secs(15);

/// Enough for a clip of several GB on a slow hard drive.
const SAVE_TIMEOUT: Duration = Duration::from_secs(300);

const SAVE_POLL: Duration = Duration::from_millis(50);

/// All are fed by OBS. It only runs once per process, so one of each is enough.
static WATCHER: Mutex<Watcher> = Mutex::new(Watcher::new());
static GAUGE: Mutex<Gauge> = Mutex::new(Gauge::new());
/// Instead of OBS's buffer, when the settings want it on the disk. Locked after the gauge.
static SPOOL: Mutex<Option<Spool>> = Mutex::new(None);
/// When OBS last gave a packet, in microseconds of its clock.
static LAST_PACKET: AtomicI64 = AtomicI64::new(0);
/// For a few seconds, when the screen capture may be dead.
static SCOUT: Mutex<Watcher> = Mutex::new(Watcher::new());
/// The loudest sample of each track since the last report, between 0 and 1. These bits sort like the
/// numbers they stand for, so the highest wins without a lock.
static PEAKS: [AtomicU32; TRACKS.len()] = [const { AtomicU32::new(0) }; TRACKS.len()];

/// Pictures per second that the scout looks at.
const SCOUT_RATE: f64 = 10.0;

/// Brightness that HDR clips announce. Windows and OBS assume the same of an unknown screen.
const HDR_PEAK_NITS: f32 = 1000.0;

/// For an encoder to give its first picture. Those that look ahead keep half a second to themselves.
const FIRST_PICTURE_TIMEOUT: Duration = Duration::from_secs(5);

/// What the clips are made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    pub width: u32,
    pub height: u32,
    pub rate: Rate,
}

/// How long the buffer is, and the memory it may use, or the room on the disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub length: Duration,
    pub bytes: u64,
    pub on_disk: bool,
}

/// Since the buffer started.
#[derive(Clone, Copy, Default)]
pub struct FrameCounts {
    pub rendered: u32,
    /// Frames that the GPU did not render in time: the previous one shows twice.
    pub late: u32,
    /// Frames that the encoder had no time for.
    pub refused: u32,
}

/// Downloads OBS next to the executable if missing. Call before any other use of OBS.
pub fn install_obs() -> Result<()> {
    let options = ObsBootstrapperOptions::new();
    log::info!("Checking OBS {}, downloaded on first launch", options.get_target_version());
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;
    match runtime.block_on(ObsBootstrapper::bootstrap(&options)).context("installing OBS")? {
        ObsBootstrapperResult::None => log::info!("OBS already present"),
        _ => log::info!("OBS installed"),
    }
    Ok(())
}

struct TrackInfo {
    name: &'static str,
    source: &'static str,
    kind: Kind,
    mono: bool,
}

/// One per track of the file, in this order. Both sources follow the Windows default device unless
/// told otherwise, and keep looking for one every few seconds when there is none. OBS picks the
/// microphone that Windows uses for calls.
const TRACKS: [TrackInfo; 2] = [
    TrackInfo { name: "PC sound", source: "wasapi_output_capture", kind: Kind::Output, mono: false },
    TrackInfo { name: "Microphone", source: "wasapi_input_capture", kind: Kind::Microphone, mono: true },
];

const AUDIO_KBPS: i64 = 192;

/// What OBS keeps when the buffer is on the disk. Well over the second between two key frames: OBS loops
/// forever once its limit leaves it none.
const OWN_BUFFER_SECONDS: u64 = 4;

/// Writes the MP4 in pieces, so that a cut leaves a readable file, then turns it into a regular one.
const MUXER_SETTINGS: &str = "movflags=hybrid_fragmented";

/// For OBS, whatever Windows uses at the time.
const DEFAULT_DEVICE: &str = "default";

const OTHERS_ID: &CStr = c"rollback_others";

const FADE_STEPS: u32 = 10;
const FADE_STEP: Duration = Duration::from_millis(4);

const STAND_IN_TIMEOUT: Duration = Duration::from_millis(300);

const SOUND_TAIL: Duration = Duration::from_millis(300);

struct Track {
    name: &'static str,
    kind: Kind,
    /// The device of the settings, for the log.
    chosen: Option<String>,
    /// What OBS was told to record.
    device: String,
    source: ObsSourceRef,
}

impl Track {
    fn start(info: &TrackInfo, index: usize, runtime: &ObsRuntime) -> Result<Self> {
        let source = ObsSourceRef::new(info.source, info.name, None, None, runtime.clone())
            .with_context(|| format!("capturing: {}", info.name))?;
        source.set_audio_mixes(AudioMixMask::from_bits(AudioMixIndex::new(index)?.bit())?)?;

        let pointer = source.__native_handle();
        let mono = info.mono;
        // Channel 0 shows the screen.
        let channel = index as u32 + 1;
        run_with_obs!(runtime, (pointer), move || {
            // SAFETY: called on the OBS thread, with a source kept alive by its handle. OBS
            // takes its own reference, and libobs-wrapper empties every channel on shutdown.
            unsafe {
                let source = pointer.raw_ptr_unchecked();
                if mono {
                    sys::obs_source_set_flags(source, sys::OBS_SOURCE_FLAG_FORCE_MONO);
                }
                // Without a volume meter of OBS, which would work all the time for a line in the log.
                let peak = (&raw const PEAKS[index]).cast_mut().cast();
                sys::obs_source_add_audio_capture_callback(source, Some(hear), peak);
                sys::obs_set_output_source(channel, source);
            }
        })?;
        Ok(Self { name: info.name, kind: info.kind, chosen: None, device: DEFAULT_DEVICE.into(), source })
    }

    /// The buffer goes on. Without the chosen device, records the one of Windows until it is back.
    fn follow_device(&mut self, chosen: Option<&str>) -> Result<()> {
        let plugged = chosen.filter(|id| audio::is_plugged(id));
        let device = plugged.unwrap_or(DEFAULT_DEVICE);
        if (self.chosen.as_deref(), self.device.as_str()) == (chosen, device) {
            return Ok(());
        }
        self.chosen = chosen.map(Into::into);
        match (chosen, plugged) {
            (Some(_), None) => log::warn!("{}: the chosen device is gone, following Windows", self.name),
            (Some(id), _) => log::info!("{}: recording {id}", self.name),
            _ => log::info!("{}: following Windows", self.name),
        }
        if self.device == device {
            return Ok(());
        }
        let id = CString::new(device)?;
        update_source(&self.source, move |settings| {
            // SAFETY: OBS lends these settings, and copies the text.
            unsafe { sys::obs_data_set_string(settings, c"device_id".as_ptr(), id.as_ptr()) }
        })?;
        self.device = device.into();
        Ok(())
    }
}

type SourcePointer = SmartPointerSendable<*mut sys::obs_source_t>;

/// What replaces the PC sound while Rollback plays its own.
struct StandIn {
    pc_sound: SourcePointer,
    /// Fed by `keep_out_of_clips`, and silent the rest of the time.
    others: SourcePointer,
}

static STAND_IN: Mutex<Option<StandIn>> = Mutex::new(None);

/// Its drop waits for the end of the current sound.
struct StandInGuard {
    _source: ObsSourceRef,
}

impl Drop for StandInGuard {
    fn drop(&mut self) {
        *lock(&STAND_IN) = None;
    }
}

impl StandInGuard {
    fn start(pc_sound: &ObsSourceRef, runtime: &ObsRuntime) -> Result<Self> {
        run_with_obs!(runtime, move || {
            // SAFETY: called on the OBS thread. Every field may be zero, for "none", and OBS copies
            // the structure. Its texts are constants.
            unsafe {
                let info = sys::obs_source_info {
                    id: OTHERS_ID.as_ptr(),
                    type_: sys::obs_source_type_OBS_SOURCE_TYPE_INPUT,
                    output_flags: sys::OBS_SOURCE_AUDIO,
                    get_name: Some(others_name),
                    create: Some(create_others),
                    destroy: Some(destroy_others),
                    ..std::mem::zeroed()
                };
                sys::obs_register_source_s(&info, size_of_val(&info));
            }
        })?;
        let source = ObsSourceRef::new(OTHERS_ID.to_str()?, "PC sound without Rollback", None, None, runtime.clone())?;
        source.set_audio_mixes(AudioMixMask::from_bits(AudioMixIndex::new(0)?.bit())?)?;
        let others = source.__native_handle();
        // After the screen and the tracks.
        let channel = TRACKS.len() as u32 + 1;
        run_with_obs!(runtime, (others), move || {
            // SAFETY: as for the tracks.
            unsafe {
                sys::obs_source_set_volume(others.raw_ptr_unchecked(), 0.0);
                sys::obs_set_output_source(channel, others.raw_ptr_unchecked());
            }
        })?;
        *lock(&STAND_IN) = Some(StandIn { pc_sound: pc_sound.__native_handle(), others: source.__native_handle() });
        Ok(Self { _source: source })
    }
}

unsafe extern "C" fn others_name(_: *mut c_void) -> *const c_char {
    c"PC sound without Rollback".as_ptr()
}

/// OBS takes null for a failure.
unsafe extern "C" fn create_others(_: *mut sys::obs_data_t, _: *mut sys::obs_source_t) -> *mut c_void {
    ptr::NonNull::<c_void>::dangling().as_ptr()
}

unsafe extern "C" fn destroy_others(_: *mut c_void) {}

impl StandIn {
    fn hear(&self, samples: &[f32], time_ns: u64) {
        let mut audio = sys::obs_source_audio {
            data: [ptr::null(); 8],
            frames: (samples.len() / audio::CHANNELS) as u32,
            speakers: sys::speaker_layout_SPEAKERS_STEREO,
            format: sys::audio_format_AUDIO_FORMAT_FLOAT,
            samples_per_sec: audio::SAMPLE_RATE,
            timestamp: time_ns,
        };
        audio.data[0] = samples.as_ptr().cast();
        // SAFETY: OBS takes sound from any thread, and copies it before it returns.
        unsafe { sys::obs_source_output_audio(self.others.raw_ptr_unchecked(), &audio) };
    }

    /// Both captures hold the same sound a few milliseconds apart: a fade hides the seam.
    fn fade(&self, to_others: bool) {
        for step in 1..=FADE_STEPS {
            let progress = step as f32 / FADE_STEPS as f32;
            let others = if to_others { progress } else { 1.0 - progress };
            // SAFETY: OBS changes volumes from any thread, and the handles keep the sources alive.
            unsafe {
                sys::obs_source_set_volume(self.others.raw_ptr_unchecked(), others);
                sys::obs_source_set_volume(self.pc_sound.raw_ptr_unchecked(), 1.0 - others);
            }
            thread::sleep(FADE_STEP);
        }
    }
}

/// Runs `play`, which plays a sound to its end, while the clips record everything else. Windows
/// can leave one program out of a capture, but only over all devices at once: too much to record
/// that way all the time, as programs that send the sound from a device to another would double it.
pub fn keep_out_of_clips(play: impl FnOnce()) {
    let stand_in = lock(&STAND_IN);
    let Some(stand_in) = stand_in.as_ref() else { return play() };
    let (stop, heard) = (AtomicBool::new(false), AtomicBool::new(false));
    thread::scope(|scope| {
        let capture = scope.spawn(|| {
            audio::capture_without_rollback(&stop, |samples, time_ns| {
                stand_in.hear(samples, time_ns);
                heard.store(true, Ordering::Relaxed);
            })
        });
        let start = Instant::now();
        while !heard.load(Ordering::Relaxed) && !capture.is_finished() && start.elapsed() < STAND_IN_TIMEOUT {
            thread::sleep(Duration::from_millis(5));
        }
        stand_in.fade(true);
        play();
        // Windows may still hold the end of the sound.
        thread::sleep(SOUND_TAIL);
        stand_in.fade(false);
        stop.store(true, Ordering::Relaxed);
        if let Ok(Err(error)) = capture.join() {
            log::warn!("The PC sound is silent for a moment, to keep Rollback's own out of clips: {error:#}");
        }
    });
}

/// OBS's game capture, drawn over the screen. It loads OBS's signed hook in the game.
struct GameLayer {
    item: ObsSceneItemRef<GameCaptureSource>,
    app: App,
    since: Instant,
    /// Whether the game loaded the hook.
    hooked: bool,
    /// Whether the outcome was logged.
    settled: bool,
}

/// For tests.
#[derive(Clone, Copy)]
pub struct Options {
    /// Looks for a black or frozen picture. This copies each frame back from the GPU, which
    /// normal use avoids.
    pub watch_picture: bool,
    /// No CI machine has a screen that a game can take away.
    pub assume_exclusive: bool,
    /// Checks the capture of any fullscreen program that stands still, exclusive or not.
    pub doubt_screen: bool,
    pub codec: Option<Codec>,
}

/// What the PC could do.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Started {
    pub encoder: &'static Encoder,
    pub hdr: bool,
}

pub struct Recorder {
    // Order matters: what is shown is dropped before the scene, then the context.
    game: Option<GameLayer>,
    /// False while a game capture replaces the screen.
    monitor_shown: bool,
    monitor: ObsSceneItemRef<<MonitorCaptureSourceBuilder as ObsSourceBuilder>::T>,
    scene: ObsSceneRef,
    output: ObsOutputRef,
    /// Where the buffer goes when it is on the disk.
    spool_dir: PathBuf,
    encoder: Option<&'static Encoder>,
    forced_codec: Option<Codec>,
    /// Frame counters of OBS when the buffer started.
    counted: (u32, u32, u32),
    watch_picture: bool,
    /// Before the tracks, which it points to.
    _stand_in: StandInGuard,
    tracks: Vec<Track>,
    detector: Detector,
    doubt: Doubt,
    /// The scout looks at one picture out of this many.
    scout_every: u32,
    /// The process whose picture the screen capture no longer follows, although it shows one.
    dead: Option<u32>,
    /// The last process game capture could not film, never tried again.
    refused: Option<u32>,
    /// For the log: the process covering the screen, and whether the screen capture is empty.
    last_state: Option<(Option<u32>, bool, bool)>,
    screen: Screen,
    assume_exclusive: bool,
    doubt_screen: bool,
    context: ObsContext,
}

impl Recorder {
    /// Starts OBS and the capture. The buffer is empty until `start_buffer`.
    pub fn new(
        screen: Screen,
        format: Format,
        options: Options,
        log_dir: &Path,
        config_dir: &Path,
        spool_dir: &Path,
    ) -> Result<Self> {
        std::fs::create_dir_all(config_dir).with_context(|| format!("creating {}", config_dir.display()))?;

        let audio = ObsAudioInfo::new(ObsSamplesPerSecond::F48000, ObsSpeakerLayout::Stereo, 960, false);

        let mut context = StartupInfo::new()
            .set_video_info(video_info(&screen, format, false))
            .set_audio_info(audio)
            .set_module_config_path(obs_path(config_dir)?)
            .set_logger(Box::new(FileLogger::from_file(&log_dir.join("obs.log"))?))
            .start()
            .context("starting OBS")?;

        let runtime = context.runtime();
        let tracks = TRACKS.iter().enumerate().map(|(index, info)| Track::start(info, index, runtime));
        let tracks = tracks.collect::<Result<Vec<_>>>()?;
        let stand_in = StandInGuard::start(&tracks[0].source, runtime).context("preparing the sounds")?;

        // DXGI rather than Windows Graphics Capture: both are as smooth, but WGC freezes behind
        // an exclusive game without a sign, while DXGI comes out empty.
        let mut scene = context.scene("main", Some(0))?;
        let monitor = context
            .source_builder::<MonitorCaptureSourceBuilder, _>("primary_screen")?
            .set_monitor_id_raw(screen.device.as_str())
            .set_capture_cursor(true)
            .set_capture_method(ObsDisplayCaptureMethod::MethodDXGI)
            .add_to_scene(&mut scene)
            .context("capturing the screen")?;

        let output_type = context.output_type("replay_buffer")?.context("replay buffer missing")?;
        let output = context.create_output(&output_type, "buffer", None)?;
        let pointer = output.__native_handle();
        run_with_obs!(context.runtime(), (pointer), move || {
            // SAFETY: called on the OBS thread, with an output kept alive by its handle. The
            // callback is a plain function without a parameter.
            unsafe {
                sys::obs_output_add_packet_callback(pointer.raw_ptr_unchecked(), Some(see_packet), ptr::null_mut());
            }
        })?;

        let detector = Detector::default();
        Ok(Self {
            game: None,
            monitor_shown: true,
            monitor,
            scene,
            output,
            spool_dir: spool_dir.to_owned(),
            encoder: None,
            forced_codec: options.codec,
            counted: (0, 0, 0),
            watch_picture: options.watch_picture,
            _stand_in: stand_in,
            tracks,
            detector,
            doubt: Doubt::default(),
            scout_every: 1,
            dead: None,
            refused: None,
            last_state: None,
            screen,
            assume_exclusive: options.assume_exclusive,
            doubt_screen: options.doubt_screen,
            context,
        })
    }

    /// Adds the game capture while a game in exclusive fullscreen hides the screen, and removes
    /// it as soon as the game leaves. The buffer goes on. To be called several times per second. Tells whether a
    /// program covers the screen.
    pub fn follow_game(&mut self) -> Result<bool> {
        let app = system::fullscreen_app();
        let hidden = app.as_ref().is_some_and(|app| app.hidden);
        let id = app.as_ref().map(|app| app.process_id);
        if self.dead.is_some() && (self.dead != id || !(self.doubt_screen || system::is_exclusive())) {
            self.dead = None;
        }
        // Without a fullscreen program, the answer would change nothing.
        let empty = app.is_some()
            && (self.assume_exclusive || self.dead.is_some() || source_width(self.monitor.inner_source())? == 0);
        if self.last_state != Some((id, empty, hidden)) {
            let name = app.as_ref().map_or("none", |app| &app.executable);
            log::debug!("Fullscreen program: {name}, screen capture {}", if empty { "empty" } else { "working" });
            self.last_state = Some((id, empty, hidden));
            if hidden {
                log::warn!("{name} hides from captures, clips will not show it");
            }
        }
        // Entering such a game is out of the question, so there is no point in checking.
        let may_enter = app.as_ref().is_some_and(|app| !app.hidden && !is_excluded(&app.executable));
        // A new capture is empty for a moment.
        let shows = !empty || self.doubt.is_looking();
        let doubtful = id.filter(|_| may_enter && shows && self.game.is_none() && self.refused != id);
        let empty = self.check_screen(doubtful)? || empty;
        let exclusive = self.detector.update(Instant::now(), id, empty);

        if let Some(game) = &self.game
            && (!exclusive || Some(game.app.process_id) != id)
        {
            log::info!("{} left exclusive fullscreen, back to the screen", game.app.executable);
            self.scene.remove_item(&game.item)?;
            self.game = None;
        }

        match (&mut self.game, app) {
            (None, Some(app)) if exclusive && self.refused != id => {
                if app.hidden || is_excluded(&app.executable) {
                    log::warn!("{} is in exclusive fullscreen and refuses game capture", app.executable);
                    self.refused = id;
                } else {
                    // Windows's own opinion, which may confirm the diagnosis one day.
                    log::info!("Windows calls this state {}", system::notification_state());
                    self.game = Some(self.add_game(app)?);
                }
            }
            (Some(game), _) if !game.settled => {
                if !game.hooked && system::has_obs_hook(game.app.process_id) {
                    game.hooked = true;
                    let rate = sys::hook_rate_HOOK_RATE_FAST;
                    update_source(game.item.inner_source(), move |settings| {
                        // SAFETY: OBS lends these settings.
                        unsafe { sys::obs_data_set_int(settings, c"hook_rate".as_ptr(), rate.into()) }
                    })?;
                }
                if source_width(game.item.inner_source())? > 0 {
                    log::info!("Game capture works in {}", game.app.executable);
                    game.settled = true;
                } else if game.since.elapsed() > HOOK_TIMEOUT
                    || (!game.hooked && game.since.elapsed() > HOOK_LOADED_AFTER)
                {
                    log::warn!("Game capture gets nothing from {}, leaving it alone", game.app.executable);
                    self.refused = id;
                    self.scene.remove_item(&game.item)?;
                    self.game = None;
                }
            }
            _ => {}
        }
        self.rest_monitor()?;
        Ok(id.is_some())
    }

    /// Looks for a capture stuck on one picture, which `app` may have caused. True once it is proven.
    fn check_screen(&mut self, app: Option<u32>) -> Result<bool> {
        let assumed = self.doubt_screen;
        let is_still = |long| lock(&GAUGE).still_for() >= long && (assumed || system::is_exclusive());
        match self.doubt.update(Instant::now(), app, is_still, || lock(&SCOUT).take_last()) {
            Step::Wait => {}
            Step::Look => {
                log::debug!("The picture stands still, checking the screen capture");
                self.scout(true)?;
            }
            Step::Renew => self.film(&self.screen.device)?,
            Step::Trust => {
                log::debug!("Nothing wrong with the screen capture");
                self.scout(false)?;
            }
            Step::Dead => {
                self.scout(false)?;
                log::warn!("The screen capture is stuck on one picture");
                self.dead = app;
                if let Some(app) = app {
                    self.detector.confirm(app);
                }
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// While a game in exclusive fullscreen hides the screen, OBS asks for it again every 3 seconds,
    /// on the thread that makes the pictures. Out of sight, it stops, until the game capture ends or
    /// loses its picture.
    fn rest_monitor(&mut self) -> Result<()> {
        let shown = match &self.game {
            Some(game) if game.settled => source_width(game.item.inner_source())? == 0,
            _ => true,
        };
        if shown != self.monitor_shown {
            log::debug!("Screen capture {}", if shown { "back" } else { "at rest" });
            self.monitor.set_visible(shown)?;
            self.monitor_shown = shown;
        }
        Ok(())
    }

    fn add_game(&mut self, app: App) -> Result<GameLayer> {
        log::info!("{} is in exclusive fullscreen, adding the game capture", app.executable);
        let id = [&app.title, &app.class, &app.executable].map(|part| encode_window_part(part)).join(":");
        let item = self
            .context
            .source_builder::<GameCaptureSourceBuilder, _>("game")?
            // Never "any fullscreen": that mode enters every game.
            .set_capture_mode(ObsGameCaptureMode::CaptureSpecificWindow)
            .set_window_raw(id)
            // Whatever happens to its window, never the program of another one.
            .set_priority(ObsWindowPriority::Executable)
            .set_capture_cursor(true)
            .set_anti_cheat_hook(true)
            // See HOOK_LOADED_AFTER.
            .set_hook_rate(ObsHookRate::Slow)
            .add_to_scene(&mut self.scene)
            .context("adding the game capture")?;
        fill_desktop(&item, &self.screen)?;
        Ok(GameLayer { item, app, since: Instant::now(), hooked: false, settled: false })
    }

    /// Empties the buffer and starts it again, possibly in another format. With `same`, nothing
    /// else than what already worked is tried.
    pub fn start_buffer(
        &mut self,
        screen: &Screen,
        format: Format,
        limits: Limits,
        same: Option<Started>,
    ) -> Result<Started> {
        let failed = self.encoder.is_some() && !self.is_buffering()?;
        self.stop_buffer()?;
        if screen.device != self.screen.device {
            self.film(&screen.device)?;
        }
        self.screen = screen.clone();
        let mut hdr = same.map_or(screen.hdr.is_some(), |same| same.hdr);
        self.set_video(format, hdr)?;
        if let Some(game) = &self.game {
            fill_desktop(&game.item, screen)?;
        }
        fill_desktop(&self.monitor, screen)?;
        self.scout_every = (format.rate.per_second() / SCOUT_RATE).max(1.0) as u32;

        let encoders = match same {
            Some(same) => vec![same.encoder],
            None => candidates(&screen.adapter_name, self.forced_codec),
        };
        let mut started = self.start_output(&encoders, format, limits, hdr);
        if hdr
            && same.is_none()
            && let Err(error) = &started
        {
            log::warn!("Recording in SDR, as no encoder here can do HDR: {error:#}");
            hdr = false;
            self.output.apply_composition(ObsOutputComposition::new())?;
            self.set_video(format, false)?;
            started = self.start_output(&encoders, format, limits, false);
        }
        let (encoder, rejected) = started?;
        log::info!("Clips are in {}", if hdr { "HDR, like the screen" } else { "SDR" });
        if failed || rejected {
            // When a clip cannot be written, or when an encoder fails, OBS stops the buffer but
            // keeps its content, and would mix it with the new one. Only a normal stop empties it.
            self.stop_output().context("emptying the buffer")?;
            self.try_encoder(encoder, format, limits)?;
        }
        self.encoder = Some(encoder);
        self.counted = self.total_frames()?;
        if self.watch_picture {
            self.watch(true)?;
        }
        Ok(Started { encoder, hdr })
    }

    /// Moves the screen capture to another screen.
    fn film(&self, device: &str) -> Result<()> {
        let device = CString::new(device)?;
        let source = self.monitor.inner_source();
        let (runtime, pointer) = (source.runtime().clone(), source.__native_handle());
        run_with_obs!(runtime, (pointer), move || {
            // SAFETY: called on the OBS thread, with a source kept alive by its handle. OBS
            // copies the settings, which are released once.
            unsafe {
                let data = sys::obs_data_create();
                sys::obs_data_set_string(data, c"monitor_id".as_ptr(), device.as_ptr());
                sys::obs_source_update(pointer.raw_ptr_unchecked(), data);
                sys::obs_data_release(data);
            }
        })?;
        Ok(())
    }

    fn set_video(&mut self, format: Format, hdr: bool) -> Result<()> {
        self.context.reset_video(video_info(&self.screen, format, hdr)).context("changing the video format")?;
        // In HDR, ordinary programs keep the brightness they have on the screen. In SDR, their
        // white stays white, and what is brighter is compressed.
        let white = self.screen.hdr.map_or(system::DEFAULT_SDR_WHITE_NITS, |hdr| hdr.sdr_white_nits) as f32;
        run_with_obs!(self.context.runtime(), (), move || {
            // SAFETY: called on the OBS thread, once the video is set. These are plain numbers, and
            // a plain function that takes no parameter.
            unsafe {
                sys::obs_set_video_levels(white, HDR_PEAK_NITS);
                // OBS starts a new thread for the pictures along with the video.
                sys::obs_queue_task(sys::obs_task_type_OBS_TASK_GRAPHICS, Some(hurry), ptr::null_mut(), false);
            }
        })?;
        Ok(())
    }

    /// Empties the buffer. Returns what was seen of the picture, when asked to watch it.
    pub fn stop_buffer(&mut self) -> Result<Option<Picture>> {
        let picture = if self.watch_picture && self.encoder.is_some() {
            self.watch(false)?;
            Some(lock(&WATCHER).take())
        } else {
            None
        };
        if self.doubt.is_looking() {
            self.scout(false)?;
            self.doubt = Doubt::default();
        }
        self.encoder = None;
        self.stop_output().context("stopping the buffer")?;
        // A clip asked for from now on has nothing to hold.
        lock(&GAUGE).reset(Duration::ZERO, 0);
        *lock(&SPOOL) = None;
        // Lets go of the encoders, which belong to the current video format.
        self.output.apply_composition(ObsOutputComposition::new())?;
        Ok(picture)
    }

    /// Asked politely, OBS first encodes all that the encoder is behind: 20 seconds and more when it
    /// cannot follow, for a buffer that is thrown away. It announces the stop slightly before the
    /// output accepts changes again.
    fn stop_output(&self) -> Result<()> {
        self.output.force_stop()?;
        let start = Instant::now();
        while self.output.is_active()? {
            ensure!(start.elapsed() < STOP_TIMEOUT, "OBS did not stop");
            thread::sleep(Duration::from_millis(5));
        }
        Ok(())
    }

    /// False when the encoder failed along the way.
    pub fn is_buffering(&self) -> Result<bool> {
        Ok(self.output.is_active()?)
    }

    /// Loudest level of each track since the last call, in dB. Negative infinity: silence.
    pub fn take_peaks(&self) -> Vec<(&'static str, f32)> {
        let peaks = PEAKS.iter().map(|peak| 20.0 * f32::from_bits(peak.swap(0, Ordering::Relaxed)).log10());
        self.tracks.iter().map(|track| track.name).zip(peaks).collect()
    }

    /// Records the devices of the settings, or those of Windows. Cheap enough to be called every
    /// second, which notices a device that comes or goes.
    pub fn follow_devices(&mut self, output: Option<&str>, microphone: Option<&str>) -> Result<()> {
        for track in &mut self.tracks {
            let chosen = match track.kind {
                Kind::Output => output,
                Kind::Microphone => microphone,
            };
            track.follow_device(chosen)?;
        }
        Ok(())
    }

    /// A game capture is on its way in: `follow_game` has to be called ten times per second.
    pub fn is_entering_game(&self) -> bool {
        self.game.as_ref().is_some_and(|game| !game.settled)
    }

    /// Keeps the first encoder that gives a picture. Also tells whether another one failed.
    fn start_output(
        &self,
        encoders: &[&'static Encoder],
        format: Format,
        limits: Limits,
        hdr: bool,
    ) -> Result<(&'static Encoder, bool)> {
        let mut rejected = false;
        for encoder in encoders.iter().copied() {
            if hdr && !encoder.codec.suits_hdr() {
                continue;
            }
            match self.try_encoder(encoder, format, limits) {
                Ok(true) => {
                    log::info!("Using {} ({}), the first that works on this PC", encoder.codec, encoder.id);
                    return Ok((encoder, rejected));
                }
                Ok(false) => log::debug!("Encoder {} is not available on this PC", encoder.id),
                Err(error) => {
                    log::warn!("Encoder {} rejected: {error:#}", encoder.id);
                    rejected = true;
                    self.stop_output()?;
                }
            }
        }
        Err(anyhow!("no video encoder works"))
    }

    /// False when OBS does not offer this encoder on this PC.
    fn try_encoder(&self, encoder: &Encoder, format: Format, limits: Limits) -> Result<bool> {
        let Some(video_type) = self.context.encoder_type(encoder.id)? else {
            return Ok(false);
        };
        let mut settings = video_type.default_settings_mut()?;
        settings.set_string("rate_control", encoder.rate_control)?;
        settings.set_int(encoder.quality_key, encoder.codec.quality())?;
        if let Some(key) = encoder.limit_key {
            settings.set_int(key, max_kbps(format.width, format.height, format.rate.per_second()))?;
        }
        settings.set_int("keyint_sec", 1)?;
        // OBS reads it there to write the clip, and wants the first letter in the highest byte. Zero leaves
        // the choice to FFmpeg.
        settings.set_int("codec_type", encoder.codec.mp4_tag().map_or(0, u32::from_be_bytes).into())?;
        if let Some(preset) = encoder.preset {
            settings.set_string("preset", preset)?;
        }
        let video = self.context.create_video_encoder(&video_type, "video", Some(settings))?;
        let mut composition = ObsOutputComposition::new().with_video_encoder(video);

        let audio_type = self.context.encoder_type("ffmpeg_aac")?.context("AAC encoder missing")?;
        for (index, track) in TRACKS.iter().enumerate() {
            let mut settings = audio_type.default_settings_mut()?;
            settings.set_int("bitrate", AUDIO_KBPS)?;
            let mix = AudioMixIndex::new(index)?;
            // The MP4 shows the encoder's name as the track's name.
            let audio = self.context.create_audio_encoder_for_mix(&audio_type, track.name, Some(settings), mix)?;
            composition = composition.with_audio_encoder_at_slot(AudioEncoderSlot::new(index)?, audio);
        }

        let mut settings = self.context.data()?;
        // With the buffer on the disk, OBS still keeps a short one, which runs the encoders. Zero: no limit.
        let (seconds, megabytes) = match limits.on_disk {
            true => (OWN_BUFFER_SECONDS, 0),
            false => (limits.length.as_secs(), limits.bytes / (1024 * 1024)),
        };
        settings.set_int("max_time_sec", seconds as i64)?;
        settings.set_int("max_size_mb", megabytes as i64)?;
        settings.set_string("muxer_settings", MUXER_SETTINGS)?;
        self.output.update_settings(settings)?;
        self.output.apply_composition(composition)?;

        lock(&GAUGE).reset(limits.length, limits.bytes);
        *lock(&SPOOL) = limits.on_disk.then(|| Spool::start(self.spool_dir.clone()));
        self.output.start()?;
        // Some drivers only fail on the first picture.
        let start = Instant::now();
        while !lock(&GAUGE).has_picture() {
            ensure!(self.output.is_active()?, "it stopped at once");
            ensure!(start.elapsed() < FIRST_PICTURE_TIMEOUT, "it gives no picture");
            thread::sleep(Duration::from_millis(5));
        }
        Ok(true)
    }

    /// Writes clips, from any thread. To be dropped before the recorder.
    pub fn saver(&self) -> Saver {
        Saver { output: self.output.clone() }
    }

    /// Has OBS hand every picture to the watcher.
    fn watch(&self, on: bool) -> Result<()> {
        self.look(&WATCHER, 1, on)
    }

    /// Looks at some of the pictures. This copies them back from the GPU: only for a moment.
    fn scout(&self, on: bool) -> Result<()> {
        *lock(&SCOUT) = Watcher::new();
        self.look(&SCOUT, self.scout_every, on)
    }

    /// Hands one picture out of `every` to `eyes`, or stops.
    fn look(&self, eyes: &'static Mutex<Watcher>, every: u32, on: bool) -> Result<()> {
        let runtime = self.context.runtime().clone();
        run_with_obs!(runtime, (), move || {
            let eyes = ptr::from_ref(eyes).cast_mut().cast();
            // SAFETY: called on the OBS thread, while the context is alive. The parameter of the
            // callback lives as long as the process.
            unsafe {
                if on {
                    sys::obs_add_raw_video_callback2(ptr::null(), every, Some(see_frame), eyes);
                } else {
                    sys::obs_remove_raw_video_callback(Some(see_frame), eyes);
                }
            }
        })?;
        Ok(())
    }

    pub fn frame_counts(&self) -> Result<FrameCounts> {
        let (now, start) = (self.total_frames()?, self.counted);
        let late = now.1.saturating_sub(start.1);
        // With a GPU encoder, OBS counts late frames as skipped too.
        let refused = now.2.saturating_sub(start.2).saturating_sub(late);
        Ok(FrameCounts { rendered: now.0.saturating_sub(start.0), late, refused })
    }

    /// Frames rendered, late, then skipped by the encoder, as OBS counts them.
    fn total_frames(&self) -> Result<(u32, u32, u32)> {
        let runtime = self.context.runtime().clone();
        Ok(run_with_obs!(runtime, (), move || {
            // SAFETY: called on the OBS thread, while the context is alive.
            unsafe {
                (
                    sys::obs_get_total_frames(),
                    sys::obs_get_lagged_frames(),
                    sys::video_output_get_skipped_frames(sys::obs_get_video()),
                )
            }
        })?)
    }
}

/// What the buffer holds right now: its length, and the size of the file it would make.
pub fn buffered() -> (Duration, u64) {
    let gauge = lock(&GAUGE);
    (gauge.length(), gauge.bytes())
}

/// The part of it that is in memory.
pub fn buffered_in_memory() -> u64 {
    let on_disk = lock(&SPOOL).as_ref().map(Spool::memory);
    on_disk.unwrap_or_else(|| lock(&GAUGE).bytes())
}

/// The disk is full, too slow or gone: the buffer has to start again in memory.
pub fn has_disk_failed() -> bool {
    lock(&SPOOL).as_ref().is_some_and(Spool::has_failed)
}

pub struct Saver {
    output: ObsOutputRef,
}

/// Where OBS stands with the last clip it was asked for.
enum Writing {
    NotStarted,
    Ongoing,
    Ended,
}

impl Saver {
    /// Writes the content of the buffer to `folder/name.mp4`, and returns once the file is
    /// complete. The buffer goes on meanwhile. One call at a time.
    pub fn save(&self, folder: &Path, name: &str) -> Result<PathBuf> {
        let path = folder.join(format!("{name}.mp4"));
        if lock(&SPOOL).is_some() {
            self.save_from_disk(&path)?;
        } else {
            self.save_from_memory(folder, name, &path)?;
        }
        let mut file = std::fs::File::open(&path).with_context(|| format!("{} was not written", path.display()))?;
        let size = file.metadata()?.len();
        mp4::check_finished(&mut file, size).with_context(|| format!("writing {}", path.display()))?;
        Ok(path)
    }

    fn save_from_disk(&self, path: &Path) -> Result<()> {
        let pressed_ns = run_with_obs!(self.output.runtime(), (), move || {
            // SAFETY: called on the OBS thread, while the context is alive. The time of the last picture.
            unsafe { sys::obs_get_video_frame_time() }
        })?;
        let start = Instant::now();
        // The encoder is a little behind the screen, and the clip must reach the press.
        while LAST_PACKET.load(Ordering::Relaxed) < (pressed_ns / 1000) as i64 && !has_disk_failed() {
            ensure!(start.elapsed() < SAVE_START_TIMEOUT, "the encoder gives nothing");
            thread::sleep(SAVE_POLL);
        }
        let groups = lock(&SPOOL).as_ref().context("the buffer stopped")?.groups();
        muxer::write(path, &self.describe()?, &groups)
    }

    /// What OBS tells its own program, in `build_command_line` of `obs-ffmpeg-mux.c`.
    fn describe(&self) -> Result<muxer::Description> {
        let pointer = self.output.__native_handle();
        run_with_obs!(self.output.runtime(), (pointer), move || {
            // SAFETY: called on the OBS thread, with an output kept alive by its handle, which keeps its
            // encoders too. Texts and headers are copied, and the settings released once.
            unsafe {
                let text = |text: *const c_char| CStr::from_ptr(text).to_string_lossy().into_owned();
                let setting = |encoder, key: &CStr| {
                    let settings = sys::obs_encoder_get_settings(encoder);
                    let value = sys::obs_data_get_int(settings, key.as_ptr());
                    sys::obs_data_release(settings);
                    value
                };
                let header = |encoder: *mut sys::obs_encoder_t| {
                    let (mut data, mut size) = (ptr::null_mut(), 0);
                    let found = sys::obs_encoder_get_extra_data(encoder, &mut data, &mut size);
                    (found && !data.is_null()).then(|| slice::from_raw_parts(data, size).to_vec())
                };
                let output = pointer.raw_ptr_unchecked();
                let video = sys::obs_output_get_video_encoder(output);
                let sounds: Vec<_> =
                    (0..TRACKS.len()).map(|track| sys::obs_output_get_audio_encoder(output, track)).collect();
                let mut screen: sys::obs_video_info = std::mem::zeroed();
                ensure!(
                    !video.is_null()
                        && sounds.iter().all(|sound| !sound.is_null())
                        && sys::obs_get_video_info(&mut screen),
                    "the buffer stopped"
                );
                // The names of FFmpeg: BT.2020, PQ and its matrix, or BT.709, then the limited range, and where
                // the colors stand between the points.
                let hdr = screen.colorspace == sys::video_colorspace_VIDEO_CS_2100_PQ;
                let colors = if hdr { [9, 16, 9, 1, 3] } else { [1, 1, 1, 1, 1] };
                let peak = if hdr { sys::obs_get_video_hdr_nominal_peak_level() as i64 } else { 0 };
                let tag = (setting(video, c"codec_type") as u32).swap_bytes();

                let mut arguments = vec!["1".into(), sounds.len().to_string(), text(sys::obs_encoder_get_codec(video))];
                let numbers = [
                    setting(video, c"bitrate"),
                    sys::obs_output_get_width(output).into(),
                    sys::obs_output_get_height(output).into(),
                ];
                arguments.extend(numbers.into_iter().chain(colors).map(|number: i64| number.to_string()));
                let numbers = [peak, screen.fps_num.into(), screen.fps_den.into(), tag.into()];
                arguments.extend(numbers.map(|number: i64| number.to_string()));
                arguments.push(text(sys::obs_encoder_get_codec(sounds[0])));
                for &sound in &sounds {
                    arguments.push(text(sys::obs_encoder_get_name(sound)));
                    let numbers = [
                        setting(sound, c"bitrate"),
                        sys::obs_encoder_get_sample_rate(sound).into(),
                        sys::obs_encoder_get_frame_size(sound) as i64,
                        sys::obs_encoder_get_priming_samples(sound).into(),
                        sys::audio_output_get_channels(sys::obs_get_audio()) as i64,
                    ];
                    arguments.extend(numbers.map(|number| number.to_string()));
                }
                // No key, as nothing is streamed.
                arguments.extend([String::new(), MUXER_SETTINGS.into()]);

                let headers = [video].into_iter().chain(sounds).map(header).collect::<Option<_>>();
                Ok(muxer::Description { arguments, headers: headers.context("an encoder has no header")? })
            }
        })?
    }

    fn save_from_memory(&self, folder: &Path, name: &str, path: &Path) -> Result<()> {
        let folder_text = folder.to_str().with_context(|| format!("path OBS cannot read: {}", folder.display()))?;
        let settings = [(c"directory", folder_text), (c"format", name), (c"extension", "mp4")];
        self.request(settings.map(|(key, value)| CString::new(value).map(|value| (key, value))))?;

        // OBS writes the path this way.
        let expected = format!("{}/{name}.mp4", folder_text.replace('\\', "/"));
        let start = Instant::now();
        let mut ended = false;
        loop {
            thread::sleep(SAVE_POLL);
            match self.writing(&expected)? {
                Writing::NotStarted if start.elapsed() > SAVE_START_TIMEOUT => bail!("OBS did not start writing"),
                Writing::NotStarted => {}
                Writing::Ongoing if start.elapsed() > SAVE_TIMEOUT => bail!("OBS is still writing after 5 minutes"),
                Writing::Ongoing => ended = false,
                // OBS says so just before it starts too, hence a second look. It does not tell
                // when it fails: the file does.
                Writing::Ended if ended => break,
                Writing::Ended => ended = true,
            }
        }
        ensure!(path.exists(), "{} was not written", path.display());
        Ok(())
    }

    fn request(&self, settings: [Result<(&'static CStr, CString), std::ffi::NulError>; 3]) -> Result<()> {
        let settings = settings.into_iter().collect::<Result<Vec<_>, _>>()?;
        let pointer = self.output.__native_handle();
        let called = run_with_obs!(self.output.runtime(), (pointer), move || {
            // SAFETY: called on the OBS thread, with an output kept alive by its handle. OBS
            // copies the strings, and the settings are released once. The replay buffer's
            // `save` takes no parameter, and an empty calldata is all zeros.
            unsafe {
                let output = pointer.raw_ptr_unchecked();
                let data = sys::obs_output_get_settings(output);
                for (key, value) in &settings {
                    sys::obs_data_set_string(data, key.as_ptr(), value.as_ptr());
                }
                sys::obs_data_release(data);
                let mut parameters: sys::calldata_t = std::mem::zeroed();
                let handler = sys::obs_output_get_proc_handler(output);
                let called = sys::proc_handler_call(handler, c"save".as_ptr(), &mut parameters);
                sys::bfree(parameters.stack.cast());
                called
            }
        })?;
        ensure!(called, "OBS refused to save the buffer");
        Ok(())
    }

    /// OBS gives the path of the last clip, except while it writes one.
    fn writing(&self, expected: &str) -> Result<Writing> {
        let pointer = self.output.__native_handle();
        let path = run_with_obs!(self.output.runtime(), (pointer), move || {
            // SAFETY: called on the OBS thread, with an output kept alive by its handle. The path
            // is copied before the calldata that holds it is freed.
            unsafe {
                let handler = sys::obs_output_get_proc_handler(pointer.raw_ptr_unchecked());
                let mut parameters: sys::calldata_t = std::mem::zeroed();
                sys::proc_handler_call(handler, c"get_last_replay".as_ptr(), &mut parameters);
                let mut path: *const c_char = ptr::null();
                let found = sys::calldata_get_string(&parameters, c"path".as_ptr(), &mut path);
                let path = (found && !path.is_null()).then(|| CStr::from_ptr(path).to_string_lossy().into_owned());
                sys::bfree(parameters.stack.cast());
                (found, path)
            }
        })?;
        Ok(match path {
            (false, _) => Writing::Ongoing,
            (true, Some(path)) if path == expected => Writing::Ended,
            _ => Writing::NotStarted,
        })
    }
}

/// HDR clips use PQ and 10 bits, as HDR10 does.
fn video_info(screen: &Screen, format: Format, hdr: bool) -> ObsVideoInfo {
    let (pixels, colors) = if hdr {
        (ObsVideoFormat::P010, ObsColorspace::CS2100PQ)
    } else {
        (ObsVideoFormat::NV12, ObsColorspace::CS709)
    };
    ObsVideoInfoBuilder::new()
        .adapter(screen.adapter_index)
        .fps_num(format.rate.frames)
        .fps_den(format.rate.seconds)
        .base_width(screen.width)
        .base_height(screen.height)
        .output_width(format.width)
        .output_height(format.height)
        .output_format(pixels)
        .colorspace(colors)
        .range(ObsVideoRange::Partial)
        // OBS Studio's own choice. Lanczos, the default here, reads the screen 25 times per pixel
        // instead of 9, on a GPU that the game needs.
        .scale_type(ObsScaleType::Bicubic)
        .build()
}

/// The clip always has the size of the desktop. A game may switch the screen to another one, or
/// draw at its own: it is stretched, as players see it, except on an ultrawide desktop, which
/// gets black bars.
fn fill_desktop(item: &impl SceneItemTrait, desktop: &Screen) -> Result<()> {
    let ultrawide = desktop.width >= desktop.height * 2;
    let bounds = if ultrawide { ObsBoundsType::ScaleInner } else { ObsBoundsType::Stretch };
    let fit = ObsTransformInfoBuilder::new().set_bounds_type(bounds);
    item.set_transform_info(&fit.build(desktop.width, desktop.height))?;
    Ok(())
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Called by OBS for each encoded packet, right before the buffer keeps it.
unsafe extern "C" fn see_packet(
    _: *mut sys::obs_output_t,
    packet: *mut sys::encoder_packet,
    _: *mut sys::encoder_packet_time,
    _: *mut c_void,
) {
    // SAFETY: OBS passes a valid packet.
    let packet = unsafe { &*packet };
    let kind = match packet.type_ == sys::obs_encoder_type_OBS_ENCODER_VIDEO {
        false => Packet::Sound,
        true if packet.keyframe => Packet::KeyFrame,
        true => Packet::Change,
    };
    let mut gauge = lock(&GAUGE);
    gauge.add(packet.dts_usec, packet.size as u64, kind);
    if let Some(spool) = &mut *lock(&SPOOL) {
        let info = spool::Packet {
            track: (kind == Packet::Sound).then_some(packet.track_idx as u32),
            pts: packet.pts,
            dts: packet.dts,
            dts_us: packet.dts_usec,
            timebase: packet.timebase_den.into(),
            size: packet.size,
            key_frame: kind == Packet::KeyFrame,
        };
        // SAFETY: OBS lends as many bytes as it says.
        let bytes = unsafe { slice::from_raw_parts(packet.data, packet.size) };
        spool.add(info, bytes, gauge.groups());
    }
    LAST_PACKET.store(packet.sys_dts_usec, Ordering::Relaxed);
}

/// Called by OBS on the thread that makes the pictures. It needs the processor for a moment, but on
/// time, even when a game keeps every core busy. The encoders keep their ordinary priority.
unsafe extern "C" fn hurry(_: *mut c_void) {
    system::hurry_this_thread();
}

/// Called by OBS with the sound of a source, in floats, one plane per channel. `peak` is one of `PEAKS`.
unsafe extern "C" fn hear(peak: *mut c_void, _: *mut sys::obs_source_t, audio: *const sys::audio_data, muted: bool) {
    if muted {
        return;
    }
    // SAFETY: `peak` points to a static. OBS passes valid sound: the planes it does not use are null,
    // the others hold as many floats as it says.
    let (peak, loudest) = unsafe {
        let audio = &*audio;
        let planes = audio.data.iter().filter(|plane| !plane.is_null());
        let samples = planes.flat_map(|plane| slice::from_raw_parts(plane.cast::<f32>(), audio.frames as usize));
        (&*peak.cast::<AtomicU32>(), samples.fold(0.0, |peak: f32, sample| peak.max(sample.abs())))
    };
    peak.fetch_max(loudest.to_bits(), Ordering::Relaxed);
}

/// Called by OBS on its video thread, with pictures in the format of the clips. `eyes` is one of the
/// watchers.
unsafe extern "C" fn see_frame(eyes: *mut c_void, frame: *mut sys::video_data) {
    // SAFETY: `eyes` points to a static. OBS passes a valid frame, whose first plane is the brightness,
    // in rows of linesize[0] bytes, and the video output exists as long as it sends frames.
    let (eyes, luma, stride, width, height, wide) = unsafe {
        let video = sys::obs_get_video();
        let (width, height) = (sys::video_output_get_width(video), sys::video_output_get_height(video));
        let wide = sys::video_output_get_format(video) == sys::video_format_VIDEO_FORMAT_P010;
        let (data, stride) = ((*frame).data[0], (*frame).linesize[0] as usize);
        if data.is_null() {
            return;
        }
        let luma = slice::from_raw_parts(data, stride * height as usize);
        (&*eyes.cast::<Mutex<Watcher>>(), luma, stride, width as usize, height as usize, wide)
    };
    lock(eyes).see(luma, stride, width, height, wide);
}

/// Changes some settings of a source, and keeps the others.
fn update_source(
    source: &impl ObsSourceTrait,
    change: impl FnOnce(*mut sys::obs_data_t) + Send + 'static,
) -> Result<()> {
    let (runtime, pointer) = (source.runtime().clone(), source.__native_handle());
    run_with_obs!(runtime, (pointer), move || {
        // SAFETY: called on the OBS thread, with a source kept alive by its handle. OBS copies the
        // settings.
        unsafe {
            let settings = sys::obs_data_create();
            change(settings);
            sys::obs_source_update(pointer.raw_ptr_unchecked(), settings);
            sys::obs_data_release(settings);
        }
    })?;
    Ok(())
}

/// Zero while a source has nothing to show.
fn source_width(source: &impl ObsSourceTrait) -> Result<u32> {
    let (runtime, pointer) = (source.runtime().clone(), source.__native_handle());
    // SAFETY: called on the OBS thread, with a source kept alive by its handle.
    Ok(run_with_obs!(runtime, (pointer), move || unsafe { sys::obs_source_get_width(pointer.raw_ptr_unchecked()) })?)
}

/// OBS separates the parts of a window identifier with colons.
fn encode_window_part(text: &str) -> String {
    text.replace('#', "#22").replace(':', "#3A")
}

/// OBS only accepts UTF-8 paths.
fn obs_path(path: &Path) -> Result<ObsPath> {
    let text = path.to_str().with_context(|| format!("path OBS cannot read: {}", path.display()))?;
    Ok(ObsPath::new(text))
}
