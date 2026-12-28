//! The only module that touches libobs, so that it can be replaced.

use std::{
    ffi::c_void,
    path::Path,
    ptr, slice,
    sync::{Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow};
use libobs_bootstrapper::{ObsBootstrapper, ObsBootstrapperOptions, ObsBootstrapperResult};
use libobs_simple::sources::windows::{
    GameCaptureSource, GameCaptureSourceBuilder, MonitorCaptureSourceBuilder, ObsDisplayCaptureMethod,
    ObsGameCaptureMode, ObsWindowPriority,
};
use libobs_wrapper::{
    context::ObsContext,
    data::{
        ObsDataSetters,
        audio::{AudioEncoderSlot, AudioMixIndex, AudioMixMask, ObsAudioInfo},
        object::ObsObjectTrait,
        output::ObsOutputPipeline,
        video::ObsVideoInfoBuilder,
    },
    enums::{ObsBoundsType, ObsColorspace, ObsSamplesPerSecond, ObsSpeakerLayout, ObsVideoFormat, ObsVideoRange},
    logger::FileLogger,
    run_with_obs,
    runtime::ObsRuntime,
    scenes::{ObsSceneItemRef, ObsSceneRef, ObsTransformInfoBuilder, SceneItemTrait},
    signals::SignalReceiver,
    sources::{
        ObsFaderScale, ObsPeakMeterType, ObsSourceAudioExt, ObsSourceBuilder, ObsSourceRef, ObsSourceTrait,
        ObsVolumeMeter, VolumeMeterFrame,
    },
    sys,
    utils::{ObsPath, StartupInfo},
};

use crate::{
    exclusive::{Detector, is_excluded},
    picture::{Picture, Watcher},
    system::{self, App, Screen},
};

/// Fixed for now. Picking a rate from the screen comes at step 4.
const FPS: u32 = 60;

/// How often the levels and the fullscreen game are checked.
const TICK: Duration = Duration::from_millis(100);

/// Time to notice an exclusive game, then to enter it.
const PICTURE_TIMEOUT: Duration = Duration::from_secs(20);

const HOOK_TIMEOUT: Duration = Duration::from_secs(10);

/// Fed by OBS while recording. OBS only runs once per process, so one is enough.
static WATCHER: Mutex<Watcher> = Mutex::new(Watcher::new());

/// An OBS 32.1.0 H.264 encoder and its constant quality settings.
struct H264Encoder {
    id: &'static str,
    rate_control: &'static str,
    quality_key: &'static str,
    preset: Option<&'static str>,
}

/// Hardware first, CPU as a last resort. AV1 and HEVC come at step 4.
const H264_ENCODERS: [H264Encoder; 4] = [
    H264Encoder { id: "obs_nvenc_h264_tex", rate_control: "CQP", quality_key: "cqp", preset: None },
    H264Encoder { id: "h264_texture_amf", rate_control: "CQP", quality_key: "cqp", preset: None },
    H264Encoder { id: "obs_qsv11_v2", rate_control: "CQP", quality_key: "cqp", preset: None },
    H264Encoder { id: "obs_x264", rate_control: "CRF", quality_key: "crf", preset: Some("veryfast") },
];

/// Temporary: quality gets tuned per codec, from measurements, at step 4.
const QUALITY: i64 = 20;

pub struct Report {
    pub encoder: &'static str,
    pub rendered: u32,
    /// Frames the GPU did not render in time.
    pub lagged: u32,
    /// Frames the encoder did not take in time.
    pub skipped: u32,
    pub picture: Picture,
    pub tracks: Vec<TrackReport>,
}

pub struct TrackReport {
    pub name: &'static str,
    /// Loudest sample, in dB below the maximum. Negative infinity when nothing was heard.
    pub peak_db: f32,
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
    mono: bool,
}

/// One per track of the file, in this order. Both sources follow the Windows default device,
/// and keep looking for one every few seconds when there is none. OBS picks the microphone
/// that Windows uses for calls.
const TRACKS: [TrackInfo; 2] = [
    TrackInfo { name: "PC sound", source: "wasapi_output_capture", mono: false },
    TrackInfo { name: "Microphone", source: "wasapi_input_capture", mono: true },
];

const AUDIO_KBPS: i64 = 192;

struct Track {
    // Order matters: the meter is dropped before its source.
    levels: SignalReceiver<VolumeMeterFrame>,
    _meter: ObsVolumeMeter,
    _source: ObsSourceRef,
}

impl Track {
    fn start(info: &TrackInfo, index: usize, runtime: &ObsRuntime) -> Result<Self> {
        let source = ObsSourceRef::new(info.source, info.name, None, None, runtime.clone())
            .with_context(|| format!("capturing: {}", info.name))?;
        source.set_audio_mixes(AudioMixMask::from_bits(AudioMixIndex::new(index)?.bit())?)?;

        let meter = source.create_volume_meter(ObsFaderScale::Logarithmic, ObsPeakMeterType::SamplePeak)?;
        let levels = meter.on_update();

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
                sys::obs_set_output_source(channel, source);
            }
        })?;
        Ok(Self { levels, _meter: meter, _source: source })
    }
}

/// OBS's game capture, drawn over the screen. It loads OBS's signed hook in the game.
struct GameLayer {
    item: ObsSceneItemRef<GameCaptureSource>,
    app: App,
    since: Instant,
    /// Whether the outcome was logged.
    settled: bool,
}

pub struct Recorder {
    // Order matters: what is shown is dropped before the scene, then the context.
    game: Option<GameLayer>,
    monitor: ObsSceneItemRef<<MonitorCaptureSourceBuilder as ObsSourceBuilder>::T>,
    scene: ObsSceneRef,
    tracks: Vec<Track>,
    detector: Detector,
    /// The last process game capture could not film, to log it only once.
    refused: Option<u32>,
    /// For the log: the process covering the screen, and whether the screen capture is empty.
    last_state: Option<(Option<u32>, bool)>,
    screen: Screen,
    /// For tests: no CI machine has a screen that a game can take away.
    assume_exclusive: bool,
    context: ObsContext,
}

impl Recorder {
    pub fn start(screen: Screen, assume_exclusive: bool, log_dir: &Path, config_dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(config_dir).with_context(|| format!("creating {}", config_dir.display()))?;

        let video = ObsVideoInfoBuilder::new()
            .adapter(screen.adapter_index)
            .fps_num(FPS)
            .fps_den(1)
            .base_width(screen.width)
            .base_height(screen.height)
            .output_width(screen.width)
            .output_height(screen.height)
            .output_format(ObsVideoFormat::NV12)
            .colorspace(ObsColorspace::CS709)
            .range(ObsVideoRange::Partial)
            .build();
        let audio = ObsAudioInfo::new(ObsSamplesPerSecond::F48000, ObsSpeakerLayout::Stereo, 960, false);

        let mut context = StartupInfo::new()
            .set_video_info(video)
            .set_audio_info(audio)
            .set_module_config_path(obs_path(config_dir)?)
            .set_logger(Box::new(FileLogger::from_file(&log_dir.join("obs.log"))?))
            .start()
            .context("starting OBS")?;

        let runtime = context.runtime();
        let tracks = TRACKS.iter().enumerate().map(|(index, info)| Track::start(info, index, runtime));
        let tracks = tracks.collect::<Result<_>>()?;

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

        let detector = Detector::default();
        Ok(Self {
            game: None,
            monitor,
            scene,
            tracks,
            detector,
            refused: None,
            last_state: None,
            screen,
            assume_exclusive,
            context,
        })
    }

    /// Waits until there is something to record, from the screen or from an exclusive game.
    pub fn wait_for_picture(&mut self) -> Result<()> {
        let end = Instant::now() + PICTURE_TIMEOUT;
        while Instant::now() < end {
            self.follow_game()?;
            let hooked = self.game.as_ref().is_some_and(|game| game.settled);
            if hooked || self.detector.has_picture(Instant::now()) {
                return Ok(());
            }
            thread::sleep(TICK);
        }
        log::warn!("Still nothing to record after {} s", PICTURE_TIMEOUT.as_secs());
        Ok(())
    }

    /// Adds the game capture while a game in exclusive fullscreen hides the screen, and removes
    /// it as soon as the game leaves. To be called every `TICK`.
    fn follow_game(&mut self) -> Result<()> {
        let app = system::fullscreen_app();
        let empty = self.assume_exclusive || source_width(self.monitor.inner_source())? == 0;
        let id = app.as_ref().map(|app| app.process_id);
        if self.last_state != Some((id, empty)) {
            let name = app.as_ref().map_or("none", |app| &app.executable);
            log::debug!("Fullscreen program: {name}, screen capture {}", if empty { "empty" } else { "working" });
            self.last_state = Some((id, empty));
        }
        let exclusive = self.detector.update(Instant::now(), id, empty);

        if let Some(game) = &self.game
            && (!exclusive || Some(game.app.process_id) != id)
        {
            log::info!("{} left exclusive fullscreen, back to the screen", game.app.executable);
            self.scene.remove_item(&game.item)?;
            self.game = None;
        }

        match (&mut self.game, app) {
            (None, Some(app)) if exclusive => {
                if !is_excluded(&app.executable) {
                    self.game = Some(self.add_game(app)?);
                } else if self.refused != id {
                    log::warn!("{} is in exclusive fullscreen and refuses game capture", app.executable);
                    self.refused = id;
                }
            }
            (Some(game), _) if !game.settled => {
                if source_width(game.item.inner_source())? > 0 {
                    log::info!("Game capture works in {}", game.app.executable);
                    game.settled = true;
                } else if game.since.elapsed() > HOOK_TIMEOUT && self.refused != id {
                    log::warn!("Game capture gets nothing from {}, see obs.log", game.app.executable);
                    self.refused = id;
                }
            }
            _ => {}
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
            .set_priority(ObsWindowPriority::Class)
            .set_capture_cursor(true)
            .set_anti_cheat_hook(true)
            .add_to_scene(&mut self.scene)
            .context("adding the game capture")?;
        // A game may run at another resolution than the recording.
        let fit = ObsTransformInfoBuilder::new().set_bounds_type(ObsBoundsType::Stretch);
        item.set_transform_info(&fit.build(self.screen.width, self.screen.height))?;
        Ok(GameLayer { item, app, since: Instant::now(), settled: false })
    }

    pub fn record(&mut self, path: &Path, duration: Duration) -> Result<Report> {
        let (output, encoder) = self.start_output(path)?;
        self.watch(true)?;
        let before = self.frame_counts()?;
        let peaks = self.listen(duration)?;
        let after = self.frame_counts()?;
        self.watch(false)?;
        output.stop().context("stopping the recording")?;

        Ok(Report {
            encoder,
            rendered: after.0.saturating_sub(before.0),
            lagged: after.1.saturating_sub(before.1),
            skipped: after.2.saturating_sub(before.2),
            picture: WATCHER.lock().unwrap_or_else(PoisonError::into_inner).take(),
            tracks: TRACKS
                .iter()
                .zip(peaks)
                .map(|(track, peak_db)| TrackReport { name: track.name, peak_db })
                .collect(),
        })
    }

    /// Waits while recording, and returns the loudest level of each track.
    fn listen(&mut self, duration: Duration) -> Result<Vec<f32>> {
        for track in &self.tracks {
            while track.levels.try_recv().is_ok() {}
        }
        let mut peaks = vec![f32::NEG_INFINITY; self.tracks.len()];
        let end = Instant::now() + duration;
        while let left = end.saturating_duration_since(Instant::now())
            && !left.is_zero()
        {
            // The queue of levels holds 32 of them, several hundred milliseconds.
            thread::sleep(left.min(TICK));
            self.follow_game()?;
            for (track, peak) in self.tracks.iter().zip(&mut peaks) {
                while let Ok(level) = track.levels.try_recv() {
                    *peak = level.peak.iter().copied().fold(*peak, f32::max);
                }
            }
        }
        Ok(peaks)
    }

    /// Actually starts each available encoder and keeps the first one that works.
    fn start_output(&self, path: &Path) -> Result<(ObsOutputPipeline, &'static str)> {
        for encoder in &H264_ENCODERS {
            match self.try_encoder(encoder, path) {
                Ok(Some(output)) => {
                    log::info!("Using encoder {}, the first in the list to start", encoder.id);
                    return Ok((output, encoder.id));
                }
                Ok(None) => log::info!("Encoder {} is not available on this PC", encoder.id),
                Err(error) => log::warn!("Encoder {} rejected: {error:#}", encoder.id),
            }
        }
        Err(anyhow!("no H.264 encoder starts"))
    }

    fn try_encoder(&self, encoder: &H264Encoder, path: &Path) -> Result<Option<ObsOutputPipeline>> {
        let Some(video_type) = self.context.encoder_type(encoder.id)? else {
            return Ok(None);
        };
        let mut settings = video_type.default_settings_mut()?;
        settings.set_string("rate_control", encoder.rate_control)?;
        settings.set_int(encoder.quality_key, QUALITY)?;
        settings.set_int("keyint_sec", 1)?;
        if let Some(preset) = encoder.preset {
            settings.set_string("preset", preset)?;
        }
        let video = self.context.create_video_encoder(&video_type, "video", Some(settings))?;

        let output_type = self.context.output_type("mp4_output")?.context("MP4 output missing")?;
        let mut settings = output_type.default_settings_mut()?;
        settings.set_string("path", obs_path(path)?)?;
        let mut pipeline = self.context.output_pipeline(&output_type, "file", Some(settings)).video_encoder(video);

        let audio_type = self.context.encoder_type("ffmpeg_aac")?.context("AAC encoder missing")?;
        for (index, track) in TRACKS.iter().enumerate() {
            let mut settings = audio_type.default_settings_mut()?;
            settings.set_int("bitrate", AUDIO_KBPS)?;
            let mix = AudioMixIndex::new(index)?;
            // The MP4 shows the encoder's name as the track's name.
            let audio = self.context.create_audio_encoder_for_mix(&audio_type, track.name, Some(settings), mix)?;
            pipeline = pipeline.audio_encoder_at_slot(AudioEncoderSlot::new(index)?, audio);
        }
        let output = pipeline.build()?;
        output.start()?;
        Ok(Some(output))
    }

    /// Has OBS hand every frame to `see_frame`. This copies each frame back from the GPU:
    /// fine for a test, to be measured or replaced before the replay buffer keeps it on.
    fn watch(&self, on: bool) -> Result<()> {
        let runtime = self.context.runtime().clone();
        run_with_obs!(runtime, (), move || {
            // SAFETY: called on the OBS thread, while the context is alive. The callback is a
            // plain function without a parameter, and OBS never calls it again once removed.
            unsafe {
                if on {
                    sys::obs_add_raw_video_callback2(ptr::null(), 1, Some(see_frame), ptr::null_mut());
                } else {
                    sys::obs_remove_raw_video_callback(Some(see_frame), ptr::null_mut());
                }
            }
        })?;
        Ok(())
    }

    /// Frames rendered, late, then skipped by the encoder, since OBS started.
    fn frame_counts(&self) -> Result<(u32, u32, u32)> {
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

/// Called by OBS on its video thread, with frames in the NV12 output format.
unsafe extern "C" fn see_frame(_: *mut c_void, frame: *mut sys::video_data) {
    // SAFETY: OBS passes a valid frame, whose first plane is the brightness, in rows of
    // linesize[0] bytes, and the video output exists as long as it sends frames.
    let (luma, stride, width, height) = unsafe {
        let video = sys::obs_get_video();
        let (width, height) = (sys::video_output_get_width(video), sys::video_output_get_height(video));
        let (data, stride) = ((*frame).data[0], (*frame).linesize[0] as usize);
        if data.is_null() {
            return;
        }
        (slice::from_raw_parts(data, stride * height as usize), stride, width as usize, height as usize)
    };
    WATCHER.lock().unwrap_or_else(PoisonError::into_inner).see(luma, stride, width, height);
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
