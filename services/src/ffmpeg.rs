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

/// An H.264 encoder and its settings. For a given size, quality comes before speed: on a graphics card,
/// the best settings are still fast.
#[derive(Debug, PartialEq, Eq)]
pub struct Encoder {
    name: &'static str,
    settings: &'static str,
}

pub static CPU: Encoder = Encoder { name: "the processor", settings: "-c:v libx264 -preset medium" };

/// Best first. An older card refuses the settings that it does not know, so plainer ones follow. They
/// come from what each maker recommends for a video that is not live. `packaging/ffmpeg.sh` ships them.
static GPU: [Encoder; 8] = [
    Encoder {
        name: "NVIDIA",
        settings: "-c:v h264_nvenc -preset p6 -tune hq -rc vbr -multipass fullres -rc-lookahead 32 \
                   -spatial-aq 1 -temporal-aq 1 -bf 3 -b_ref_mode middle",
    },
    Encoder {
        name: "NVIDIA, no reference B-frames",
        settings: "-c:v h264_nvenc -preset p6 -tune hq -rc vbr -multipass fullres -rc-lookahead 32 \
                   -spatial-aq 1 -temporal-aq 1 -bf 3",
    },
    Encoder {
        name: "NVIDIA, plain",
        settings: "-c:v h264_nvenc -preset p5 -tune hq -rc vbr -multipass fullres -spatial-aq 1",
    },
    Encoder {
        name: "AMD",
        settings: "-c:v h264_amf -quality quality -rc vbr_peak -vbaq true -preencode true \
                   -high_motion_quality_boost_enable true -preanalysis true -max_b_frames 3 -bf 3 \
                   -pa_adaptive_mini_gop true -pa_lookahead_buffer_depth 40 -pa_taq_mode 2",
    },
    Encoder { name: "AMD, plain", settings: "-c:v h264_amf -quality quality -rc vbr_peak -vbaq true" },
    // Intel looks ahead in one way up to its 10th generation, in another one since.
    Encoder { name: "Intel", settings: "-c:v h264_qsv -preset veryslow -look_ahead 1 -look_ahead_depth 40 -bf 3" },
    Encoder {
        name: "Intel, extended",
        settings: "-c:v h264_qsv -preset veryslow -extbrc 1 -look_ahead_depth 40 -bf 3",
    },
    Encoder { name: "Intel, plain", settings: "-c:v h264_qsv -preset slower" },
];

/// Changes with the settings of any encoder, whichever one this PC uses.
pub fn every_setting() -> String {
    std::iter::once(&CPU).chain(&GPU).map(|encoder| encoder.settings).collect::<Vec<_>>().join("\n")
}

impl Encoder {
    pub fn arguments(&self) -> Vec<&'static str> {
        self.settings.split_ascii_whitespace().collect()
    }

    /// A few pictures, encoded for nothing.
    fn trial(&self) -> Vec<&'static str> {
        let mut args = vec!["-f", "lavfi", "-i", "color=black:s=640x360:r=30:d=0.2"];
        args.extend(self.arguments());
        args.extend(["-b:v", "1M", "-pix_fmt", "yuv420p", "-f", "null", "-"]);
        args
    }

    pub fn is_gpu(&self) -> bool {
        self != &CPU
    }

    /// FFmpeg goes back to the CPU by itself when the graphics card does not know the codec.
    pub fn decoding(&self) -> &'static [&'static str] {
        if cfg!(windows) && self.is_gpu() { &["-hwaccel", "d3d11va"] } else { &[] }
    }
}

pub struct Ffmpeg {
    program: PathBuf,
    encoder: OnceLock<&'static Encoder>,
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
        let mut command = self.command();
        command.args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
        let output = self.start(&mut command)?.wait_with_output()?;
        ensure!(output.status.success(), "FFmpeg failed: {}", String::from_utf8_lossy(&output.stderr).trim());
        Ok(output.stdout)
    }

    fn start(&self, command: &mut Command) -> Result<Child> {
        let child = command.spawn().with_context(|| format!("starting {}", self.program.display()))?;
        #[cfg(windows)]
        if let Err(error) = job::end_with_this_program(&child) {
            log::warn!("FFmpeg may outlive Rollback: {error}");
        }
        Ok(child)
    }

    /// Runs to the end, or until `cancel`, which gives `Ok(false)`. `progress` gets the seconds
    /// already written.
    pub fn write(&self, args: &[String], cancel: &AtomicBool, mut progress: impl FnMut(f64)) -> Result<bool> {
        let mut command = self.command();
        command.args(["-progress", "pipe:1", "-nostats"]).args(args);
        let mut child = self.start(command.stdout(Stdio::piped()).stderr(Stdio::piped()))?;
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
    pub fn encoder(&self) -> &'static Encoder {
        self.encoder.get_or_init(|| {
            let works = |encoder: &&Encoder| {
                self.read(&encoder.trial())
                    .map_err(|error| log::debug!("{} is not available: {error:#}", encoder.name))
                    .is_ok()
            };
            let found = GPU.iter().find(works).unwrap_or(&CPU);
            log::info!("Exports use {}", found.name);
            found
        })
    }
}

/// Windows ends FFmpeg with this program, even when the task manager ends it.
#[cfg(windows)]
mod job {
    use std::{io, os::windows::io::AsRawHandle, process::Child, ptr, sync::OnceLock};

    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
    };

    pub fn end_with_this_program(child: &Child) -> io::Result<()> {
        // A handle that only Windows closes, when this process ends.
        static JOB: OnceLock<usize> = OnceLock::new();
        let job = *JOB.get_or_init(|| {
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: the structure is local and passed with its size. Without a job, both calls only fail.
            unsafe {
                let job = CreateJobObjectW(ptr::null(), ptr::null());
                let size = size_of_val(&limits) as u32;
                SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size);
                job as usize
            }
        });
        // SAFETY: both handles are open.
        let done = unsafe { AssignProcessToJobObject(job as _, child.as_raw_handle()) };
        if done == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
    }
}

fn lock(child: &Mutex<Child>) -> std::sync::MutexGuard<'_, Child> {
    child.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Before the path of a clip. FFmpeg would otherwise go by the content, and some formats only name other
/// files or addresses to open.
pub const CLIP: [&str; 3] = ["-f", "mov", "-i"];

/// A path as an argument.
pub fn text(path: &Path) -> Result<&str> {
    path.to_str().with_context(|| format!("path that FFmpeg cannot read: {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No test machine has a graphics card. FFmpeg still reads the settings first: a word that it does
    /// not know would send everyone to the next ones without a sound.
    #[test]
    fn ffmpeg_knows_the_settings_of_every_graphics_card() {
        let ffmpeg = crate::testing::ffmpeg();
        // The FFmpeg of a Linux distribution has fewer encoders than the one that is shipped.
        let known = String::from_utf8(ffmpeg.read(&["-encoders"]).unwrap()).unwrap();
        for encoder in &GPU {
            if !cfg!(windows) && !known.contains(encoder.arguments()[1]) {
                continue;
            }
            let Err(error) = ffmpeg.read(&encoder.trial()) else { continue };
            let error = format!("{error:#}");
            let refused =
                ["Unknown encoder", "Unrecognized option", "Undefined constant", "Error setting", "Error parsing"];
            assert!(!refused.iter().any(|reason| error.contains(reason)), "{}: {error}", encoder.name);
        }
    }
}
