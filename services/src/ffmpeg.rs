//! Runs FFmpeg, as a separate low priority process: a game in front always wins.

use std::{
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Mutex, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use anyhow::{Context, Result, bail, ensure};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoder {
    Nvenc,
    Amf,
    Quicksync,
    Cpu,
}

impl Encoder {
    /// Hardware first, CPU as a last resort.
    const ALL: [Self; 4] = [Self::Nvenc, Self::Amf, Self::Quicksync, Self::Cpu];

    pub const fn arguments(self) -> &'static [&'static str] {
        match self {
            Self::Nvenc => &[
                "-c:v",
                "h264_nvenc",
                "-preset",
                "p5",
                "-tune",
                "hq",
                "-multipass",
                "fullres",
                "-rc",
                "vbr",
                "-spatial-aq",
                "1",
            ],
            Self::Amf => &["-c:v", "h264_amf", "-quality", "quality", "-rc", "vbr_peak"],
            Self::Quicksync => &["-c:v", "h264_qsv", "-preset", "slow"],
            Self::Cpu => &["-c:v", "libx264", "-preset", "medium"],
        }
    }

    /// FFmpeg goes back to the CPU by itself when the graphics card does not know the codec.
    pub const fn decoding(self) -> &'static [&'static str] {
        match self {
            Self::Cpu => &[],
            _ if cfg!(windows) => &["-hwaccel", "d3d11va"],
            _ => &[],
        }
    }
}

pub struct Ffmpeg {
    program: PathBuf,
    encoder: OnceLock<Encoder>,
}

impl Ffmpeg {
    pub fn new(program: PathBuf) -> Self {
        Self { program, encoder: OnceLock::new() }
    }

    fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        command.args(["-hide_banner", "-nostdin", "-loglevel", "error"]).stdin(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            const IDLE_PRIORITY_CLASS: u32 = 0x40;
            command.creation_flags(CREATE_NO_WINDOW | IDLE_PRIORITY_CLASS);
        }
        command
    }

    /// Runs to the end and gives what it wrote on its output.
    pub fn read(&self, args: &[&str]) -> Result<Vec<u8>> {
        let output = self.command().args(args).output().with_context(|| self.missing())?;
        ensure!(output.status.success(), "FFmpeg failed: {}", String::from_utf8_lossy(&output.stderr).trim());
        Ok(output.stdout)
    }

    fn missing(&self) -> String {
        format!("starting {}", self.program.display())
    }

    /// Runs to the end, or until `cancel`, which gives `Ok(false)`. `progress` gets the seconds
    /// already written.
    pub fn write(&self, args: &[String], cancel: &AtomicBool, mut progress: impl FnMut(f64)) -> Result<bool> {
        let mut command = self.command();
        command.args(["-progress", "pipe:1", "-nostats"]).args(args);
        let mut child =
            command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().with_context(|| self.missing())?;
        let output = child.stdout.take().context("no output")?;
        let mut errors = child.stderr.take().context("no error output")?;
        // Read on the side: FFmpeg would wait forever once this pipe is full.
        let errors = thread::spawn(move || {
            let mut text = String::new();
            let _ = errors.by_ref().take(16 * 1024).read_to_string(&mut text);
            let _ = std::io::copy(&mut errors, &mut std::io::sink());
            text
        });

        let child = Mutex::new(child);
        let finished = AtomicBool::new(false);
        thread::scope(|scope| {
            scope.spawn(|| {
                while !finished.load(Ordering::Relaxed) {
                    if cancel.load(Ordering::Relaxed) {
                        let _ = lock(&child).kill();
                        break;
                    }
                    thread::sleep(Duration::from_millis(50));
                }
            });
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                // In microseconds, despite its name in some versions.
                if let Some(time) = line.strip_prefix("out_time_us=").and_then(|time| time.parse::<f64>().ok()) {
                    progress((time / 1e6).max(0.0));
                }
            }
            finished.store(true, Ordering::Relaxed);
        });
        let status = child.into_inner().unwrap_or_else(PoisonError::into_inner).wait()?;
        if cancel.load(Ordering::Relaxed) {
            return Ok(false);
        }
        if !status.success() {
            bail!("FFmpeg failed: {}", errors.join().unwrap_or_default().trim());
        }
        Ok(true)
    }

    /// The first encoder that really works on this PC. FFmpeg lists those it was built with, not
    /// those the graphics card has: only a try tells.
    pub fn encoder(&self) -> Encoder {
        *self.encoder.get_or_init(|| {
            let works = |encoder: &Encoder| {
                let mut args = vec!["-f", "lavfi", "-i", "color=black:s=640x360:r=30:d=0.2"];
                args.extend(encoder.arguments());
                args.extend(["-b:v", "1M", "-pix_fmt", "yuv420p", "-f", "null", "-"]);
                self.read(&args).map_err(|error| log::debug!("{encoder:?} is not available: {error:#}")).is_ok()
            };
            let found = Encoder::ALL.into_iter().find(works).unwrap_or(Encoder::Cpu);
            log::info!("Exports use {found:?}");
            found
        })
    }
}

fn lock(child: &Mutex<Child>) -> std::sync::MutexGuard<'_, Child> {
    child.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A path as an argument.
pub fn text(path: &Path) -> Result<&str> {
    path.to_str().with_context(|| format!("path that FFmpeg cannot read: {}", path.display()))
}
