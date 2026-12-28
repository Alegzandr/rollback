//! Shared by the tests.

use std::{
    fs,
    ops::Deref,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU32, Ordering},
};

use crate::ffmpeg::Ffmpeg;

/// A folder of its own, deleted at the end.
pub struct Folder(PathBuf);

impl Folder {
    pub fn new(name: &str) -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("rollback-{name}-{}-{number}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Deref for Folder {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn ffmpeg() -> Ffmpeg {
    Ffmpeg::new("ffmpeg".into())
}

/// Like the engine's clips: a key frame per second, a stereo track then a mono one.
pub fn make_clip(path: &Path, seconds: u32, size: &str, fps: u32) {
    let status = Command::new("ffmpeg")
        .args(["-loglevel", "error", "-nostdin", "-y"])
        .args(["-f", "lavfi", "-i", &format!("testsrc2=s={size}:r={fps}:d={seconds}")])
        .args(["-f", "lavfi", "-i", &format!("sine=440:d={seconds}")])
        .args(["-f", "lavfi", "-i", &format!("anullsrc=cl=mono:d={seconds}")])
        .args(["-map", "0", "-map", "1", "-map", "2", "-c:v", "libx264", "-preset", "ultrafast", "-bf", "2"])
        .args(["-g", &fps.to_string(), "-pix_fmt", "yuv420p", "-c:a", "aac", "-ac:a:0", "2"])
        .arg(path)
        .status()
        .expect("the tests need FFmpeg");
    assert!(status.success());
}
