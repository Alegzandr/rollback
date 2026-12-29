//! Runs FFmpeg, as a separate low priority process: a game in front always wins.

use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use anyhow::{Context, Result, ensure};

pub struct Ffmpeg {
    program: PathBuf,
}

impl Ffmpeg {
    pub fn new(program: PathBuf) -> Self {
        Self { program }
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
        let output =
            self.command().args(args).output().with_context(|| format!("starting {}", self.program.display()))?;
        ensure!(output.status.success(), "FFmpeg failed: {}", String::from_utf8_lossy(&output.stderr).trim());
        Ok(output.stdout)
    }
}

/// A path as an argument.
pub fn text(path: &Path) -> Result<&str> {
    path.to_str().with_context(|| format!("path that FFmpeg cannot read: {}", path.display()))
}
