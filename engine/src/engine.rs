//! The main loop: the settings, the shortcut, the screen and the buffer.

use std::{
    path::Path,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};

use crate::{
    args::Args,
    capture::{Format, FrameCounts, Limits, Options, Recorder, Started, buffered},
    config::{Config, ConfigFile},
    encoders::Maker,
    estimate::Estimator,
    rate::{CPU_MAX, Rate},
    save::{Request, Worker},
    shortcut::{self, Registration},
    status::{RateReason, Status},
    system::{self, App, Hdr, Screen, Sound},
};

/// Between two looks at the fullscreen game. The shortcut does not wait for it.
const TICK: Duration = Duration::from_millis(100);

/// Between two looks at the settings and the screen.
const SLOW_TICK: Duration = Duration::from_secs(1);

/// Screens may change several times in a row, when one is plugged in for example.
const SETTLE: Duration = Duration::from_secs(2);

/// Before trying again when the buffer does not start.
const RETRY: Duration = Duration::from_secs(5);

/// Between two looks at the frames that were lost.
const LOSS_TICK: Duration = Duration::from_secs(10);

/// An encoder that loses more than this for two looks in a row cannot follow.
const MAX_REFUSED: f64 = 0.05;

/// Everything that needs a new buffer when it changes.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Setup {
    screen: Screen,
    format: Format,
    limits: Limits,
    rate_reason: RateReason,
}

impl Setup {
    /// `lowered`: by how many steps the encoder needs a lower rate.
    fn read(config: &Config, memory: u64, lowered: u32, assume_hdr: bool) -> Result<Self> {
        let mut screen = system::primary_screen()?;
        if assume_hdr && screen.hdr.is_none() {
            screen.hdr = Some(Hdr { sdr_white_nits: 200 });
        }
        let rate_reason = match config.fps {
            _ if lowered > 0 => RateReason::EncoderLimit,
            None => RateReason::Automatic,
            Some(asked) if asked > screen.refresh_hz => RateReason::ScreenLimit,
            Some(_) => RateReason::Settings,
        };
        Ok(Self {
            format: format_for(config, &screen, lowered),
            rate_reason,
            limits: Limits { length: config.clip_length(), bytes: memory / 4 },
            screen,
        })
    }

    fn log(&self) {
        let (screen, format) = (&self.screen, &self.format);
        log::info!(
            "Primary screen: {}, desktop at {}x{}, {} Hz, driven by {} (adapter {})",
            screen.device,
            screen.width,
            screen.height,
            screen.refresh_hz,
            screen.adapter_name,
            screen.adapter_index
        );
        if let Some(hdr) = screen.hdr {
            log::info!("Windows shows it in HDR, with ordinary white at {} nits", hdr.sdr_white_nits);
        }
        log::info!(
            "Keeping the last {} s in {}x{} at {} frames per second ({}), in {} MB of memory at most",
            self.limits.length.as_secs(),
            format.width,
            format.height,
            format.rate,
            self.rate_reason.text(),
            self.limits.bytes / (1024 * 1024)
        );
    }
}

/// Keeps the shape of the screen. OBS wants a width in multiples of 4 and an even height.
fn format_for(config: &Config, screen: &Screen, lowered: u32) -> Format {
    let height = config.resolution.unwrap_or(screen.height).clamp(2, screen.height);
    let width = (u64::from(screen.width) * u64::from(height) + u64::from(screen.height) / 2) / u64::from(screen.height);
    let rate = Rate::choose(config.fps, screen.refresh_hz, lowered);
    Format { width: (width as u32 & !3).max(4), height: height & !1, rate }
}

/// The name of a clip's application, from its executable.
fn application_name(app: Option<&App>) -> String {
    match app {
        Some(app) if !app.is_shell() => {
            let name = &app.executable;
            let has_extension = name.to_ascii_lowercase().ends_with(".exe");
            if has_extension { name[..name.len() - 4].to_owned() } else { name.clone() }
        }
        _ => "Desktop".into(),
    }
}

pub fn run(args: &Args, data_dir: &Path, log_dir: &Path) -> Result<()> {
    let memory = system::total_memory()?;
    let mut file = ConfigFile::open(data_dir.join("config.toml"))?;
    log::info!("Settings in {}", file.path().display());
    let mut config = match file.changed() {
        Some(Ok(config)) => config,
        Some(Err(error)) => {
            report_bad_settings(&error, "the default ones");
            Config::default()
        }
        None => Config::default(),
    };

    let mut lowered = 0;
    let mut setup = Setup::read(&config, memory, lowered, args.assume_hdr)?;
    let options =
        Options { watch_picture: args.watch_picture, assume_exclusive: args.assume_exclusive, codec: args.codec };
    let mut recorder = Recorder::new(setup.screen.clone(), setup.format, options, log_dir, &data_dir.join("obs"))?;
    // Dropped before the recorder.
    let video_dir = system::videos_dir()?.join("Rollback");
    let mut worker = Worker::start(recorder.saver(), video_dir);

    let mut started = start_buffer(&mut recorder, &mut setup, &config, &mut lowered)?;
    let mut estimator = Estimator::new(started.encoder.codec, setup.format);
    let mut losses = Losses::new();
    let mut shortcut = register(&config, true);
    system::catch_quit();

    let start = Instant::now();
    let mut last_slow_tick = start;
    // A new setup, and since when.
    let mut wanted: Option<(Setup, Instant)> = None;
    let mut last_restart = start;
    let mut fitted = None;
    while !system::quit_requested() && args.run_for.is_none_or(|limit| start.elapsed().as_secs() < limit) {
        if shortcut::wait(TICK) {
            worker.save(request(&config));
            log_quality(&mut recorder)?;
            let (buffered, buffered_bytes) = buffered();
            log_status(&Status {
                recording: recorder.is_buffering()?,
                encoder: started.encoder,
                hdr: started.hdr,
                screen: setup.screen.clone(),
                format: setup.format,
                rate_reason: setup.rate_reason,
                limits: setup.limits,
                buffered,
                buffered_bytes,
                estimates: estimator.estimates(setup.limits),
                shortcut_works: shortcut.is_some(),
                fullscreen_program: system::foreground_app().is_some_and(|app| app.covers_screen && !app.is_shell()),
            });
        }
        recorder.follow_levels();
        recorder.follow_game()?;

        if last_slow_tick.elapsed() < SLOW_TICK {
            continue;
        }
        last_slow_tick = Instant::now();

        match file.changed() {
            Some(Ok(new)) => {
                log::info!("Settings changed");
                if (new.fps, new.resolution) != (config.fps, config.resolution) {
                    lowered = 0;
                }
                if new.shortcut != config.shortcut {
                    shortcut = None;
                }
                config = new;
                if shortcut.is_none() {
                    shortcut = register(&config, true);
                }
            }
            Some(Err(error)) => report_bad_settings(&error, "the previous ones"),
            // The program that has the shortcut may leave.
            None if shortcut.is_none() => shortcut = register(&config, false),
            None => {}
        }

        estimator.measure(buffered(), setup.limits);
        if losses.look(recorder.frame_counts()?) && setup.format.rate.can_be_lowered() {
            log::warn!("The encoder cannot follow, lowering the frame rate");
            lowered += 1;
        }

        // Fails for a moment while a screen is plugged or a driver restarts.
        let current = match Setup::read(&config, memory, lowered, args.assume_hdr) {
            Ok(current) => current,
            Err(error) => {
                log::debug!("Screen not readable: {error:#}");
                continue;
            }
        };
        if current.screen != setup.screen && lowered > 0 {
            // Another GPU may drive the new screen.
            lowered = 0;
            continue;
        }
        let size = system::current_size(&setup.screen);
        if size != fitted {
            fitted = size;
            if let Some((width, height)) = size {
                log::info!("The screen shows {width}x{height}, clips keep the shape of the desktop");
            }
        }
        if current == setup {
            wanted = None;
        } else if wanted.as_ref().is_none_or(|(waiting, _)| *waiting != current) {
            wanted = Some((current, Instant::now()));
        }
        let settled = wanted.as_ref().is_some_and(|(_, since)| since.elapsed() >= SETTLE);
        let stopped = !recorder.is_buffering()? && last_restart.elapsed() >= RETRY;
        // Clips already asked for come from the old buffer.
        if (settled || stopped) && !worker.is_busy() {
            let format = setup.format;
            if let Some((new, _)) = wanted.take_if(|_| settled) {
                log::info!("The screen or the settings changed, starting a new buffer");
                setup = new;
            } else {
                log::warn!("The buffer stopped, starting it again");
            }
            last_restart = Instant::now();
            match start_buffer(&mut recorder, &mut setup, &config, &mut lowered) {
                Ok(new) => {
                    // A restart in the same format keeps what is known of its size.
                    if new != started || setup.format != format {
                        estimator = Estimator::new(new.encoder.codec, setup.format);
                    }
                    started = new;
                }
                Err(error) => log::error!("The buffer does not start: {error:#}"),
            }
            losses = Losses::new();
        }
    }

    log::info!("Quitting");
    drop(shortcut);
    drop(worker);
    if let Some(picture) = recorder.stop_buffer()? {
        log::info!("Picture changed in {} of {} frames, {} black", picture.changed, picture.frames, picture.black);
        if let Some(problem) = picture.problem() {
            log::warn!("{problem}");
        }
    }
    Ok(())
}

/// Also lowers the rate when only the CPU can encode, before anything is recorded.
fn start_buffer(recorder: &mut Recorder, setup: &mut Setup, config: &Config, lowered: &mut u32) -> Result<Started> {
    setup.log();
    let mut started = recorder.start_buffer(&setup.screen, setup.format, setup.limits)?;
    let too_fast = |setup: &Setup| config.fps.is_none() && setup.format.rate.per_second() > CPU_MAX;
    if started.encoder.maker == Maker::Cpu && too_fast(setup) {
        log::warn!("No GPU encoder works, using the CPU at a lower frame rate");
        while too_fast(setup) {
            *lowered += 1;
            setup.format = format_for(config, &setup.screen, *lowered);
        }
        setup.rate_reason = RateReason::EncoderLimit;
        setup.log();
        started = recorder.start_buffer(&setup.screen, setup.format, setup.limits)?;
    }
    Ok(started)
}

/// Watches the frames that never reach the clips.
struct Losses {
    since: Instant,
    counts: FrameCounts,
    /// How many looks in a row found an encoder that cannot follow.
    overloaded: u32,
}

impl Losses {
    fn new() -> Self {
        Self { since: Instant::now(), counts: FrameCounts::default(), overloaded: 0 }
    }

    /// True when the encoder cannot follow. Takes what `frame_counts` gives, at any time.
    fn look(&mut self, counts: FrameCounts) -> bool {
        if self.since.elapsed() < LOSS_TICK {
            return false;
        }
        let rendered = counts.rendered.saturating_sub(self.counts.rendered);
        let late = counts.late.saturating_sub(self.counts.late);
        let refused = counts.refused.saturating_sub(self.counts.refused);
        if late + refused > 0 {
            log::info!("In the last 10 s: {late} frames late, {refused} refused by the encoder, of {rendered}");
        }
        self.since = Instant::now();
        self.counts = counts;
        self.overloaded = if exceeds(refused, rendered) { self.overloaded + 1 } else { 0 };
        if self.overloaded < 2 {
            return false;
        }
        self.overloaded = 0;
        true
    }
}

fn exceeds(refused: u32, rendered: u32) -> bool {
    f64::from(refused) > f64::from(rendered) * MAX_REFUSED
}

fn log_status(status: &Status) {
    let estimates = status.estimates;
    log::info!(
        "Estimates ({}): {:.1} MB per clip, up to {:.1} MB of memory, {} s at most",
        if estimates.measured { "measured" } else { "cautious guess" },
        estimates.clip_bytes as f64 / 1e6,
        estimates.memory_bytes as f64 / 1e6,
        estimates.longest_clip.as_secs()
    );
    log::debug!("{status:?}");
}

fn request(config: &Config) -> Request {
    Request {
        pressed: Instant::now(),
        time: chrono::Local::now(),
        application: application_name(system::foreground_app().as_ref()),
        folder: config.folder.clone(),
    }
}

/// Repeated failures stay silent.
fn register(config: &Config, first_try: bool) -> Option<Registration> {
    match Registration::new(&config.shortcut).context("the shortcut does not work") {
        Ok(registration) => {
            log::info!("Press {} to save a clip", config.shortcut);
            Some(registration)
        }
        Err(error) => {
            if first_try {
                log::error!("{error:#}");
                system::play(Sound::Failure);
            }
            None
        }
    }
}

fn report_bad_settings(error: &anyhow::Error, kept: &str) {
    log::error!("Settings not understood, using {kept}: {error:#}");
    system::play(Sound::Failure);
}

fn log_quality(recorder: &mut Recorder) -> Result<()> {
    let frames = recorder.frame_counts()?;
    log::info!(
        "Since the buffer started: {} frames, {} of them late, {} refused by the encoder",
        frames.rendered,
        frames.late,
        frames.refused
    );
    for (track, peak_db) in recorder.take_peaks() {
        if peak_db.is_finite() {
            log::info!("{track} peaks at {peak_db:.0} dB");
        } else {
            log::info!("{track} is silent");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(width: u32, height: u32, refresh_hz: u32) -> Screen {
        Screen {
            device: String::new(),
            width,
            height,
            refresh_hz,
            adapter_index: 0,
            adapter_name: String::new(),
            hdr: None,
        }
    }

    #[test]
    fn clips_keep_the_shape_of_the_screen() {
        let format = |resolution, width, height| {
            let config = Config { resolution, ..Config::default() };
            let format = format_for(&config, &screen(width, height, 144), 0);
            (format.width, format.height)
        };
        assert_eq!(format(None, 2560, 1440), (2560, 1440));
        assert_eq!(format(Some(1080), 2560, 1440), (1920, 1080));
        assert_eq!(format(Some(1080), 1280, 960), (1280, 960));
        assert_eq!(format(Some(1080), 3440, 1440), (2580, 1080));
    }

    #[test]
    fn clips_are_named_after_the_program() {
        let app = |executable: &str| App {
            process_id: 1,
            title: String::new(),
            class: String::new(),
            executable: executable.into(),
            covers_screen: true,
        };
        assert_eq!(application_name(Some(&app("osu!.exe"))), "osu!");
        assert_eq!(application_name(Some(&app("Explorer.EXE"))), "Desktop");
        assert_eq!(application_name(None), "Desktop");
    }
}
