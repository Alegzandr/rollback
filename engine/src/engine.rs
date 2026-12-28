//! The main loop: the settings, the shortcut, the screen and the buffer.

use std::{
    path::Path,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};

use crate::{
    args::{Args, BACKGROUND},
    capture::{Format, Limits, Options, Recorder},
    config::{Config, ConfigFile},
    save::{Request, Worker},
    shortcut::{self, Registration},
    system::{self, App, Screen, Sound},
    update::{Moment, Updater},
};

/// Between two looks at the fullscreen game. The shortcut does not wait for it.
const TICK: Duration = Duration::from_millis(100);

/// Between two looks at the settings and the screen.
const SLOW_TICK: Duration = Duration::from_secs(1);

/// Screens may change several times in a row, when one is plugged in for example.
const SETTLE: Duration = Duration::from_secs(2);

/// Before trying again when the buffer does not start.
const RETRY: Duration = Duration::from_secs(5);

const AUTO_FPS: u32 = 60;

/// Everything that needs a new buffer when it changes.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Setup {
    screen: Screen,
    format: Format,
    limits: Limits,
}

impl Setup {
    fn read(config: &Config, memory: u64) -> Result<Self> {
        let screen = system::primary_screen()?;
        Ok(Self {
            format: format_for(config, &screen),
            limits: Limits { length: config.clip_length(), bytes: memory / 4 },
            screen,
        })
    }

    fn log(&self, config: &Config) {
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
        let why = match config.fps {
            None => "automatic, fixed for now",
            Some(asked) if asked != format.fps => "the most this screen allows",
            Some(_) => "from the settings",
        };
        log::info!(
            "Keeping the last {} s in {}x{} at {} frames per second ({why}), in {} MB of memory at most",
            self.limits.length.as_secs(),
            format.width,
            format.height,
            format.fps,
            self.limits.bytes / (1024 * 1024)
        );
    }
}

/// Keeps the shape of the screen. OBS wants a width in multiples of 4 and an even height.
fn format_for(config: &Config, screen: &Screen) -> Format {
    let height = config.resolution.unwrap_or(screen.height).clamp(2, screen.height);
    let width = (u64::from(screen.width) * u64::from(height) + u64::from(screen.height) / 2) / u64::from(screen.height);
    let fps = config.fps.unwrap_or(AUTO_FPS).min(screen.refresh_hz.max(1));
    Format { width: (width as u32 & !3).max(4), height: height & !1, fps }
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

pub fn run(args: &Args, updater: &Updater, data_dir: &Path, log_dir: &Path) -> Result<()> {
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

    let mut setup = Setup::read(&config, memory)?;
    let options = Options { watch_picture: args.watch_picture, assume_exclusive: args.assume_exclusive };
    let mut recorder = Recorder::new(setup.screen.clone(), setup.format, options, log_dir, &data_dir.join("obs"))?;
    // Dropped before the recorder.
    let video_dir = system::videos_dir()?.join("Rollback");
    let mut worker = Worker::start(recorder.saver(), video_dir);

    setup.log(&config);
    recorder.start_buffer(&setup.screen, setup.format, setup.limits)?;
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
        }
        recorder.follow_levels();
        recorder.follow_game()?;

        if last_slow_tick.elapsed() < SLOW_TICK {
            continue;
        }
        last_slow_tick = Instant::now();

        let moment = Moment { running: start.elapsed(), buffer: setup.limits.length };
        if !worker.is_busy() && updater.should_apply(&moment) && updater.apply(&[BACKGROUND.into()]) {
            break;
        }

        match file.changed() {
            Some(Ok(new)) => {
                log::info!("Settings changed");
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

        // Fails for a moment while a screen is plugged or a driver restarts.
        let current = match Setup::read(&config, memory) {
            Ok(current) => current,
            Err(error) => {
                log::debug!("Screen not readable: {error:#}");
                continue;
            }
        };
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
            if let Some((new, _)) = wanted.take_if(|_| settled) {
                log::info!("The screen or the settings changed, starting a new buffer");
                setup = new;
                setup.log(&config);
            } else {
                log::warn!("The buffer stopped, starting it again");
            }
            last_restart = Instant::now();
            if let Err(error) = recorder.start_buffer(&setup.screen, setup.format, setup.limits) {
                log::error!("The buffer does not start: {error:#}");
            }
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
        "Since the buffer started: {} frames, {} of them late, {} skipped by the encoder",
        frames.rendered,
        frames.lagged,
        frames.skipped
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
        Screen { device: String::new(), width, height, refresh_hz, adapter_index: 0, adapter_name: String::new() }
    }

    #[test]
    fn clips_keep_the_shape_of_the_screen() {
        let format = |resolution, width, height| {
            let config = Config { resolution, ..Config::default() };
            let format = format_for(&config, &screen(width, height, 144));
            (format.width, format.height)
        };
        assert_eq!(format(None, 2560, 1440), (2560, 1440));
        assert_eq!(format(Some(1080), 2560, 1440), (1920, 1080));
        assert_eq!(format(Some(1080), 1280, 960), (1280, 960));
        assert_eq!(format(Some(1080), 3440, 1440), (2580, 1080));
    }

    #[test]
    fn the_rate_stops_at_the_screen() {
        let fps =
            |fps, refresh_hz| format_for(&Config { fps, ..Config::default() }, &screen(1920, 1080, refresh_hz)).fps;
        assert_eq!((fps(None, 480), fps(Some(120), 144), fps(Some(240), 144)), (60, 120, 144));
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
