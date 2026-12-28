//! Rollback's engine.
//!
//! Step 2 of the engine brief: record the primary screen for a few seconds, in SDR, with the
//! PC sound and the microphone on two tracks,
//! without a buffer, using each capture method in turn.

#[cfg(not(windows))]
compile_error!("Rollback only targets Windows 11 (x86_64-pc-windows-msvc).");

#[cfg(windows)]
mod args;
#[cfg(windows)]
mod capture;
#[cfg(windows)]
mod picture;
#[cfg(windows)]
mod system;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    app::main()
}

#[cfg(windows)]
mod app {
    use std::{fs, path::Path, process::ExitCode, thread, time::Duration};

    use anyhow::{Context, Result};
    use simplelog::{ColorChoice, CombinedLogger, ConfigBuilder, LevelFilter, TermLogger, TerminalMode, WriteLogger};

    use crate::{
        args::{Args, USAGE},
        capture::{Method, Recorder, install_obs},
        system::{self, Sound},
    };

    pub fn main() -> ExitCode {
        let args = match Args::parse(std::env::args().skip(1)) {
            Ok(Some(args)) => args,
            Ok(None) => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            Err(message) => {
                eprintln!("{message}\n\n{USAGE}");
                return ExitCode::from(2);
            }
        };

        let result = run(&args);
        if let Err(error) = &result {
            log::error!("{error:#}");
            // The log file may not be open yet.
            eprintln!("Failed: {error:#}");
            system::play(Sound::Failure);
        }
        system::pause_if_own_console();
        if result.is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
    }

    fn run(args: &Args) -> Result<()> {
        let data_dir = system::local_app_data()?.join("Rollback");
        let log_dir = data_dir.join("logs");
        fs::create_dir_all(&log_dir).with_context(|| format!("creating {}", log_dir.display()))?;
        open_log(&log_dir.join("engine.log"))?;
        log::info!("Rollback {}, logs in {}", env!("CARGO_PKG_VERSION"), log_dir.display());

        // Must come before reading the screen size, which Windows would otherwise scale down.
        system::enable_dpi_awareness();

        let video_dir = system::videos_dir()?.join("Rollback");
        fs::create_dir_all(&video_dir).with_context(|| format!("creating {}", video_dir.display()))?;

        install_obs()?;

        for second in (1..=args.delay).rev() {
            log::info!("Starting in {second} s, switch to your game");
            thread::sleep(Duration::from_secs(1));
        }

        log::info!("Windows build {}, {} monitor(s)", system::windows_build(), system::monitor_count());

        // Read after the countdown: a fullscreen game may have changed the resolution.
        let screen = system::primary_screen()?;
        log::info!(
            "Primary screen: {} at {}x{}, {} Hz, driven by {} (adapter {})",
            screen.device,
            screen.width,
            screen.height,
            screen.refresh_hz,
            screen.adapter_name,
            screen.adapter_index
        );

        match system::scaling_for(&screen.device) {
            Ok(scaling) => log::info!(
                "Scaling reported by Windows: {}, on a {}x{} monitor",
                scaling.kind,
                scaling.native_width,
                scaling.native_height
            ),
            Err(error) => log::warn!("Scaling unknown: {error:#}"),
        }

        let mut recorder = Recorder::start(screen, &log_dir, &data_dir.join("obs"))?;

        // One method failing must not hide how the others do.
        let mut failed = false;
        for &method in &args.methods {
            if let Err(error) = record(&mut recorder, method, &video_dir, Duration::from_secs(args.duration)) {
                log::error!("{}: {error:#}", method.name());
                failed = true;
            }
        }
        anyhow::ensure!(!failed, "not every method could record");
        Ok(())
    }

    fn record(recorder: &mut Recorder, method: Method, video_dir: &Path, duration: Duration) -> Result<()> {
        recorder.use_method(method)?;
        let stamp = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S");
        let path = video_dir.join(format!("{stamp}_{}.mp4", method.name()));

        system::play(Sound::Start);
        let report = recorder.record(&path, duration)?;
        let size = fs::metadata(&path).with_context(|| format!("{} was not written", path.display()))?.len();
        anyhow::ensure!(size > 0, "{} is empty", path.display());

        log::info!(
            "{}: {} ({:.1} MB), encoder {}, {} frames rendered, {} of them late, {} skipped by the encoder",
            method.name(),
            path.display(),
            size as f64 / 1_000_000.0,
            report.encoder,
            report.rendered,
            report.lagged,
            report.skipped
        );
        let picture = &report.picture;
        log::info!(
            "{}: picture changed in {} of {} frames, {} black",
            method.name(),
            picture.changed,
            picture.frames,
            picture.black
        );
        for track in &report.tracks {
            if track.peak_db.is_finite() {
                log::info!("{}: {} peaks at {:.0} dB", method.name(), track.name, track.peak_db);
            } else {
                log::info!("{}: {} is silent", method.name(), track.name);
            }
        }
        match picture.problem() {
            Some(problem) => {
                log::warn!("{}: {problem}", method.name());
                system::play(Sound::Failure);
            }
            None => system::play(Sound::Success),
        }
        Ok(())
    }

    fn open_log(path: &Path) -> Result<()> {
        let file = fs::File::create(path).with_context(|| format!("creating {}", path.display()))?;
        let mut builder = ConfigBuilder::new();
        // Local time, as in clip names. Falls back to UTC if Windows does not tell.
        let _ = builder.set_time_offset_to_local();
        let config = builder.build();
        CombinedLogger::init(vec![
            TermLogger::new(LevelFilter::Info, config.clone(), TerminalMode::Stdout, ColorChoice::Never),
            WriteLogger::new(LevelFilter::Debug, config, file),
        ])
        .context("opening the log")
    }
}
