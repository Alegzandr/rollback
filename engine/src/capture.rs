//! The only module that touches libobs, so that it can be replaced.

use std::{path::Path, thread, time::Duration};

use anyhow::{Context, Result, anyhow};
use libobs_bootstrapper::{ObsBootstrapper, ObsBootstrapperOptions, ObsBootstrapperResult};
use libobs_simple::sources::windows::{MonitorCaptureSourceBuilder, ObsDisplayCaptureMethod};
use libobs_wrapper::{
    context::ObsContext,
    data::{
        ObsDataSetters, ObsObjectUpdater,
        audio::{AudioEncoderSlot, AudioMixIndex, ObsAudioInfo},
        output::ObsOutputPipeline,
        video::ObsVideoInfoBuilder,
    },
    enums::{ObsColorspace, ObsSamplesPerSecond, ObsSpeakerLayout, ObsVideoFormat, ObsVideoRange},
    logger::FileLogger,
    run_with_obs,
    scenes::{ObsSceneItemRef, ObsSceneRef},
    sources::ObsSourceBuilder,
    sys,
    utils::{ObsPath, StartupInfo},
};

use crate::system::Screen;

/// Fixed for now. Picking a rate from the screen comes at step 4.
const FPS: u32 = 60;

/// Time for the first frame to arrive after switching methods.
const WARM_UP: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Dxgi,
    Wgc,
}

impl Method {
    pub fn name(self) -> &'static str {
        match self {
            Self::Dxgi => "dxgi",
            Self::Wgc => "wgc",
        }
    }

    fn obs(self) -> ObsDisplayCaptureMethod {
        match self {
            Self::Dxgi => ObsDisplayCaptureMethod::MethodDXGI,
            Self::Wgc => ObsDisplayCaptureMethod::MethodWgc,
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

pub struct Recorder {
    // Order matters: the source and scene are dropped before the context.
    item: ObsSceneItemRef<<MonitorCaptureSourceBuilder as ObsSourceBuilder>::T>,
    _scene: ObsSceneRef,
    context: ObsContext,
}

impl Recorder {
    pub fn start(screen: &Screen, method: Method, log_dir: &Path, config_dir: &Path) -> Result<Self> {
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

        let mut scene = context.scene("screen", Some(0))?;
        let item = context
            .source_builder::<MonitorCaptureSourceBuilder, _>("primary_screen")?
            .set_monitor_id_raw(screen.device.as_str())
            .set_capture_cursor(true)
            .set_capture_method(method.obs())
            .add_to_scene(&mut scene)
            .context("capturing the screen")?;

        Ok(Self { item, _scene: scene, context })
    }

    pub fn use_method(&mut self, method: Method) -> Result<()> {
        self.item.inner_source_mut().create_updater()?.set_capture_method(method.obs())?.update()?;
        thread::sleep(WARM_UP);
        Ok(())
    }

    pub fn record(&self, path: &Path, duration: Duration) -> Result<Report> {
        let (output, encoder) = self.start_output(path)?;
        let before = self.frame_counts()?;
        thread::sleep(duration);
        let after = self.frame_counts()?;
        output.stop().context("stopping the recording")?;

        Ok(Report {
            encoder,
            rendered: after.0.saturating_sub(before.0),
            lagged: after.1.saturating_sub(before.1),
            skipped: after.2.saturating_sub(before.2),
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

/// OBS only accepts UTF-8 paths.
fn obs_path(path: &Path) -> Result<ObsPath> {
    let text = path.to_str().with_context(|| format!("path OBS cannot read: {}", path.display()))?;
    Ok(ObsPath::new(text))
}
