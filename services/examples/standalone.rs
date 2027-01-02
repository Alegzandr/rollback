//! Runs the services without recording, to work on the interface on any system:
//!
//! ```text
//! cargo run --example standalone -- DATA_FOLDER CLIPS_FOLDER PIPE
//! ```
//!
//! Then type `save FILE`, `hidden FILE`, `full`, `game`, `desktop`, `leave` or `quit`. The recycle bin is a folder.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use rollback_services::{Host, Options, Problem, Saved, Services, SoundDevice, SoundDevices, Status};

const GB: u64 = 1024 * 1024 * 1024;

struct Desk {
    bin: PathBuf,
    startup: AtomicBool,
}

impl Host for Desk {
    fn check_settings(&self, text: &str) -> Result<()> {
        ensure!(!text.contains("F12"), "Windows reserves F12");
        Ok(())
    }

    fn space(&self, _: &Path) -> Result<(u64, u64)> {
        Ok((812 * GB, 1000 * GB))
    }

    fn same_disk(&self, _: &Path, _: &Path) -> bool {
        true
    }

    fn disk(&self, _: &Path) -> Option<u32> {
        Some(1)
    }

    fn recycle(&self, file: &Path) -> Result<()> {
        fs::rename(file, self.bin.join(file.file_name().context("no name")?))?;
        Ok(())
    }

    fn engine_memory(&self) -> u64 {
        60_000_000
    }

    fn sound_devices(&self) -> Result<SoundDevices> {
        let device = |id: &str, name: &str, is_default| SoundDevice { id: id.into(), name: name.into(), is_default };
        Ok(SoundDevices {
            outputs: vec![device("a", "Headset (Arctis 7)", true), device("b", "Speakers (Realtek Audio)", false)],
            microphones: vec![device("c", "Microphone (Arctis 7)", true), device("d", "Microphone (Webcam)", false)],
        })
    }

    fn preview_alert(&self, volume: u32) {
        log::info!(target: "rollback", "The sound of a saved clip, at {volume} %");
    }

    fn starts_with_windows(&self) -> bool {
        self.startup.load(Ordering::Relaxed)
    }

    fn start_with_windows(&self, start: bool) -> Result<()> {
        self.startup.store(start, Ordering::Relaxed);
        Ok(())
    }
}

struct Log;

impl log::Log for Log {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.target().starts_with("rollback")
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            eprintln!("{} {}", record.level(), record.args());
        }
    }

    fn flush(&self) {}
}

fn main() -> Result<()> {
    let _ = log::set_logger(&Log).map(|()| log::set_max_level(log::LevelFilter::Debug));
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [data, clips, pipe] = args.as_slice() else { anyhow::bail!("expected: DATA_FOLDER CLIPS_FOLDER PIPE") };
    let data_dir = PathBuf::from(data);
    let bin = data_dir.join("bin");
    fs::create_dir_all(&bin)?;
    let ffmpeg = std::env::var_os("ROLLBACK_FFMPEG").map_or_else(|| "ffmpeg".into(), PathBuf::from);
    let options = Options { data_dir, default_folder: clips.into(), ffmpeg, pipe: pipe.clone() };
    let services = Services::start(options, Desk { bin, startup: true.into() })?;

    let mut status = Status {
        measured: true,
        buffer_seconds: 300.0,
        buffer_bytes: 11 * GB / 10,
        max_bytes: 8 * GB,
        memory_bytes: 8 * GB,
        disk_bytes: 400 * GB,
        disk_refused: false,
        clip_rate: 11 * GB / 10 / 300,
        busy_rate: 11 * GB / 10 / 300,
        screen_width: 2560,
        screen_height: 1440,
        max_fps: 240.0,
        width: 1920,
        height: 1080,
        fps: 60.0,
        codec: "av1".into(),
        shortcut: true,
        paused: false,
        game_in_front: false,
    };
    services.set_status(status.clone());
    for line in std::io::stdin().lines() {
        match line?.trim() {
            "quit" => {
                services.quit_interface();
                let asked = Instant::now();
                while services.has_interface() && asked.elapsed() < Duration::from_secs(2) {
                    thread::sleep(Duration::from_millis(20));
                }
                break;
            }
            "full" => services.save_failed(Problem::DiskFull),
            "leave" => services.close_interface(),
            command @ ("game" | "desktop") => {
                status.game_in_front = command == "game";
                services.set_status(status.clone());
            }
            command => {
                if let Some((word @ ("save" | "hidden"), path)) = command.split_once(' ') {
                    let game_hidden = word == "hidden";
                    let app = if game_hidden { "VALORANT-Win64-Shipping" } else { "cs2" }.into();
                    let saved = Saved { path: path.into(), app, taken_at: chrono::Local::now(), game_hidden };
                    services.clip_saved(saved);
                }
            }
        }
    }
    Ok(())
}
