//! Rollback's engine.
//!
//! Keeps the last minutes of the primary screen in memory, with the
//! PC sound and the microphone on two tracks, and writes them to a file on a global shortcut.

// No console: the engine lives next to the clock.
#![windows_subsystem = "windows"]

#[cfg(not(windows))]
compile_error!("Rollback only targets Windows 10 and 11 (x86_64-pc-windows-msvc).");

#[cfg(windows)]
mod args;
#[cfg(windows)]
mod audio;
#[cfg(windows)]
mod capture;
#[cfg(windows)]
mod config;
#[cfg(windows)]
mod encoders;
#[cfg(windows)]
mod engine;
#[cfg(windows)]
mod estimate;
#[cfg(windows)]
mod exclusions;
#[cfg(windows)]
mod exclusive;
#[cfg(windows)]
mod frozen;
#[cfg(windows)]
mod gauge;
#[cfg(windows)]
mod library;
#[cfg(windows)]
mod mp4;
#[cfg(windows)]
mod muxer;
#[cfg(windows)]
mod picture;
#[cfg(windows)]
mod rate;
#[cfg(windows)]
mod save;
#[cfg(windows)]
mod shortcut;
#[cfg(windows)]
mod sound;
#[cfg(windows)]
mod spool;
#[cfg(windows)]
mod status;
#[cfg(windows)]
mod system;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod update;
#[cfg(windows)]
mod window;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    app::main()
}

#[cfg(windows)]
mod app {
    use std::{
        fs,
        path::Path,
        process::{Command, ExitCode},
        sync::Arc,
    };

    use anyhow::{Context, Result};
    use simplelog::{ConfigBuilder, LevelFilter, WriteLogger};

    use crate::{
        args::{Args, BACKGROUND, USAGE},
        capture::install_obs,
        engine::{self, Exit},
        exclusions,
        sound::{Sound, play},
        system::{self, Instance},
        tray,
        update::{self, Restarted, Updater},
    };

    /// Not 1, which the task manager gives to what it ends: see `system::ended_by_hand`.
    const FAILED: u8 = 3;

    pub fn main() -> ExitCode {
        let restarted = update::answer_installer();
        // Without a console, texts only show when the output goes to a file or another program.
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

        if let Some(process) = args.ended_by_hand {
            return if system::ended_by_hand(process) { ExitCode::SUCCESS } else { ExitCode::from(FAILED) };
        }

        match run(&args, restarted) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                log::error!("{error:#}");
                // The log file may not be open yet.
                eprintln!("Failed: {error:#}");
                play(Sound::Failure);
                // The sound stops with the process.
                std::thread::sleep(std::time::Duration::from_secs(2));
                ExitCode::from(FAILED)
            }
        }
    }

    fn run(args: &Args, restarted: Restarted) -> Result<()> {
        let Some(instance) = Instance::claim()? else {
            if !args.background {
                tray::ask_running_engine_to_open();
            }
            return Ok(());
        };
        let data_dir = system::local_app_data()?.join("Rollback");
        let log_dir = data_dir.join("logs");
        fs::create_dir_all(&log_dir).with_context(|| format!("creating {}", log_dir.display()))?;
        // What happened before a crash stays readable after the next start.
        for name in ["engine", "obs"] {
            let _ = fs::rename(log_dir.join(format!("{name}.log")), log_dir.join(format!("{name}.previous.log")));
        }
        open_log(&log_dir.join("engine.log"))?;
        log::info!("Rollback {}, logs in {}", env!("CARGO_PKG_VERSION"), log_dir.display());
        log::info!("Windows build {}, {} monitor(s)", system::windows_build(), system::monitor_count());

        // OBS looks for its game hook in ../../data too, and would then register it for every
        // Vulkan game. No such folder exists two levels above this one.
        std::env::set_current_dir(&log_dir)?;
        // Must come before reading the screen size, which Windows would otherwise scale down.
        system::enable_dpi_awareness();
        system::stay_fast_in_background();
        if args.install_obs {
            return install_obs();
        }
        let updater = Arc::new(Updater::new(restarted, args.updates_from.as_deref()));
        // Downloaded during an earlier run. The buffer has not started, so nothing is lost.
        let options: Vec<String> = std::env::args().skip(1).collect();
        if updater.apply(&options) {
            return Ok(());
        }
        exclusions::follow(&data_dir, args.exclusions_from.as_deref());
        install_obs()?;
        let exit = engine::run(args, &updater, &data_dir, &log_dir)?;
        // The next engine must not find this one.
        drop(instance);
        if exit == Exit::Relaunch {
            Command::new(std::env::current_exe()?)
                .args(std::env::args().skip(1).filter(|arg| arg != BACKGROUND))
                .arg(BACKGROUND)
                .spawn()
                .context("starting Rollback again")?;
        }
        Ok(())
    }

    fn open_log(path: &Path) -> Result<()> {
        let file = fs::File::create(path).with_context(|| format!("creating {}", path.display()))?;
        let mut builder = ConfigBuilder::new();
        // Local time, as in clip names. Falls back to UTC if Windows does not tell.
        let _ = builder.set_time_offset_to_local();
        WriteLogger::init(LevelFilter::Debug, builder.build(), file).context("opening the log")
    }
}
