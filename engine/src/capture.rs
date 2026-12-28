//! The only module that touches libobs, so that it can be replaced.

use std::{
    any::Any,
    ffi::c_void,
    path::Path,
    ptr, slice,
    sync::{Mutex, PoisonError},
    thread,
    time::Duration,
};

use anyhow::{Context, Result, anyhow};
use libobs_bootstrapper::{ObsBootstrapper, ObsBootstrapperOptions, ObsBootstrapperResult};
use libobs_simple::sources::windows::{
    MonitorCaptureSourceBuilder, ObsDisplayCaptureMethod, ObsWindowCaptureMethod, ObsWindowPriority,
    WindowCaptureSourceBuilder,
};
use libobs_wrapper::{
    context::ObsContext,
    data::{
        ObsDataSetters,
        audio::{AudioEncoderSlot, AudioMixIndex, ObsAudioInfo},
        output::ObsOutputPipeline,
        video::ObsVideoInfoBuilder,
    },
    enums::{ObsColorspace, ObsSamplesPerSecond, ObsSpeakerLayout, ObsVideoFormat, ObsVideoRange},
    logger::FileLogger,
    run_with_obs,
    scenes::ObsSceneRef,
    sources::ObsSourceBuilder,
    sys,
    utils::{ObsPath, StartupInfo},
};

use crate::{
    picture::{Picture, Watcher},
    system::{self, Screen},
};

/// Fixed for now. Picking a rate from the screen comes at step 4.
const FPS: u32 = 60;

/// Time for the first frame to arrive after switching methods.
const WARM_UP: Duration = Duration::from_secs(2);

/// Fed by OBS while recording. OBS only runs once per process, so one is enough.
static WATCHER: Mutex<Watcher> = Mutex::new(Watcher::new());

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// The whole screen, through desktop duplication.
    Dxgi,
    /// The whole screen, through Windows Graphics Capture.
    Wgc,
    /// Only the foreground window, through Windows Graphics Capture. Nothing is injected.
    Window,
    /// Only the foreground window, copied the old way (BitBlt). Nothing is injected.
    Bitblt,
}

impl Method {
    pub fn name(self) -> &'static str {
        match self {
            Self::Dxgi => "dxgi",
            Self::Wgc => "wgc",
            Self::Window => "window",
            Self::Bitblt => "bitblt",
        }
    }
}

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

/// Keeps a scene and its only source alive.
struct Shown {
    _item: Box<dyn Any>,
    _scene: ObsSceneRef,
}

pub struct Recorder {
    // Order matters: what is shown is dropped before the context.
    shown: Option<Shown>,
    screen: Screen,
    context: ObsContext,
}

impl Recorder {
    pub fn start(screen: Screen, log_dir: &Path, config_dir: &Path) -> Result<Self> {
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

        let context = StartupInfo::new()
            .set_video_info(video)
            .set_audio_info(audio)
            .set_module_config_path(obs_path(config_dir)?)
            .set_logger(Box::new(FileLogger::from_file(&log_dir.join("obs.log"))?))
            .start()
            .context("starting OBS")?;

        Ok(Self { shown: None, screen, context })
    }

    /// Shows a new scene, which makes OBS shut down the capture of the previous one.
    pub fn use_method(&mut self, method: Method) -> Result<()> {
        let mut scene = self.context.scene(method.name(), Some(0))?;
        let item: Box<dyn Any> = match method {
            Method::Dxgi => Box::new(self.add_screen(&mut scene, ObsDisplayCaptureMethod::MethodDXGI)?),
            Method::Wgc => Box::new(self.add_screen(&mut scene, ObsDisplayCaptureMethod::MethodWgc)?),
            Method::Window => Box::new(self.add_foreground_window(&mut scene, ObsWindowCaptureMethod::MethodWgc)?),
            Method::Bitblt => Box::new(self.add_foreground_window(&mut scene, ObsWindowCaptureMethod::MethodBitBlt)?),
        };
        self.shown = Some(Shown { _item: item, _scene: scene });
        thread::sleep(WARM_UP);
        Ok(())
    }

    fn add_screen(&self, scene: &mut ObsSceneRef, method: ObsDisplayCaptureMethod) -> Result<impl Any + use<>> {
        self.context
            .source_builder::<MonitorCaptureSourceBuilder, _>("primary_screen")?
            .set_monitor_id_raw(self.screen.device.as_str())
            .set_capture_cursor(true)
            .set_capture_method(method)
            .add_to_scene(scene)
            .context("capturing the screen")
    }

    fn add_foreground_window(
        &self,
        scene: &mut ObsSceneRef,
        method: ObsWindowCaptureMethod,
    ) -> Result<impl Any + use<>> {
        let window = system::foreground_window()?;
        log::info!(
            "Foreground window: {}, {}x{}, class {}",
            window.executable,
            window.width,
            window.height,
            window.class
        );
        let id = [&window.title, &window.class, &window.executable].map(|part| encode_window_part(part)).join(":");
        self.context
            .source_builder::<WindowCaptureSourceBuilder, _>("foreground_window")?
            .set_window_raw(id)
            .set_priority(ObsWindowPriority::Class)
            .set_cursor(true)
            .set_client_area(false)
            .set_capture_method(method)
            .add_to_scene(scene)
            .context("capturing the foreground window")
    }

    pub fn record(&self, path: &Path, duration: Duration) -> Result<Report> {
        let (output, encoder) = self.start_output(path)?;
        self.watch(true)?;
        let before = self.frame_counts()?;
        thread::sleep(duration);
        let after = self.frame_counts()?;
        self.watch(false)?;
        output.stop().context("stopping the recording")?;

        Ok(Report {
            encoder,
            rendered: after.0.saturating_sub(before.0),
            lagged: after.1.saturating_sub(before.1),
            skipped: after.2.saturating_sub(before.2),
            picture: WATCHER.lock().unwrap_or_else(PoisonError::into_inner).take(),
        })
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

        // OBS's MP4 output requires an audio track. It stays silent until step 2.
        let audio_type = self.context.encoder_type("ffmpeg_aac")?.context("AAC encoder missing")?;
        let audio = self.context.create_audio_encoder_for_mix(&audio_type, "audio", None, AudioMixIndex::new(0)?)?;

        let output_type = self.context.output_type("mp4_output")?.context("MP4 output missing")?;
        let mut settings = output_type.default_settings_mut()?;
        settings.set_string("path", obs_path(path)?)?;
        let output = self
            .context
            .output_pipeline(&output_type, "file", Some(settings))
            .video_encoder(video)
            .audio_encoder_at_slot(AudioEncoderSlot::new(0)?, audio)
            .build()?;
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

/// OBS separates the parts of a window identifier with colons.
fn encode_window_part(text: &str) -> String {
    text.replace('#', "#22").replace(':', "#3A")
}

/// OBS only accepts UTF-8 paths.
fn obs_path(path: &Path) -> Result<ObsPath> {
    let text = path.to_str().with_context(|| format!("path OBS cannot read: {}", path.display()))?;
    Ok(ObsPath::new(text))
}
