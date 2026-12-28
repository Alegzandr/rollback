//! Rollback's engine.
//!
//! Keeps the last minutes of the primary screen in memory, with the
//! PC sound and the microphone on two tracks, and writes them to a file on a global shortcut.

#[cfg(not(windows))]
compile_error!("Rollback only targets Windows 11 (x86_64-pc-windows-msvc).");

#[cfg(windows)]
mod args;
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
mod exclusive;
#[cfg(windows)]
mod gauge;
#[cfg(windows)]
mod mp4;
#[cfg(windows)]
mod picture;
#[cfg(windows)]
mod rate;
#[cfg(windows)]
mod save;
#[cfg(windows)]
mod shortcut;
#[cfg(windows)]
mod status;
#[cfg(windows)]
mod system;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    app::main()
}

#[cfg(windows)]
mod app {
    use std::{fs, path::Path, process::ExitCode};

    use anyhow::{Context, Result};
    use simplelog::{ColorChoice, CombinedLogger, ConfigBuilder, LevelFilter, TermLogger, TerminalMode, WriteLogger};

    use crate::{
        args::{Args, USAGE},
        capture::install_obs,
        engine,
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

        if let Err(error) = run(&args) {
            log::error!("{error:#}");
            // The log file may not be open yet.
            eprintln!("Failed: {error:#}");
            system::play(Sound::Failure);
            system::pause_if_own_console();
            return ExitCode::FAILURE;
        }
        ExitCode::SUCCESS
    }

    fn run(args: &Args) -> Result<()> {
        let data_dir = system::local_app_data()?.join("Rollback");
        let log_dir = data_dir.join("logs");
        fs::create_dir_all(&log_dir).with_context(|| format!("creating {}", log_dir.display()))?;
        open_log(&log_dir.join("engine.log"))?;
        log::info!("Rollback {}, logs in {}", env!("CARGO_PKG_VERSION"), log_dir.display());
        log::info!("Windows build {}, {} monitor(s)", system::windows_build(), system::monitor_count());

        // Must come before reading the screen size, which Windows would otherwise scale down.
        system::enable_dpi_awareness();
        install_obs()?;
        engine::run(args, &data_dir, &log_dir)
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
