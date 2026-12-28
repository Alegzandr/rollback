//! `config.toml`: the only settings, read again whenever the file changes.

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use anyhow::{Context, Result};
use serde::{Deserialize, Deserializer, de::Error};

use crate::shortcut::Shortcut;

const DEFAULT_FILE: &str = "\
# Rollback settings. Changes apply as soon as this file is saved.
# A change of length, resolution or frame rate empties the buffer.

# A single key, or a combination such as \"Ctrl+Shift+F8\".
shortcut = \"F8\"

# Length of a clip in seconds, 15 or more. Rollback never uses more than a quarter of the
# PC's memory, so a very long clip may come out shorter.
clip_seconds = 300

# \"native\", or a lower height such as 1080. The shape of the picture never changes.
resolution = \"native\"

# \"auto\" follows the screen without exceeding 120. Or any number up to its refresh rate.
fps = \"auto\"

# Where clips go, such as 'D:\\Clips', between single quotes. Empty: Videos\\Rollback, which also
# takes over when this folder cannot be used.
folder = ''

# The most that clips may take, in GB. Past it, the oldest ones go to the recycle bin, never the
# favorites. \"auto\": a tenth of the disk, between 25 and 200 GB.
max_space = \"auto\"

# The sound output and the microphone to record, by their Windows identifiers, which engine.log
# lists. Empty: whatever Windows uses, which also takes over while a chosen device is unplugged.
sound_device = ''
microphone_device = ''
";

pub const MIN_CLIP_SECONDS: u32 = 15;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub shortcut: Shortcut,
    pub clip_seconds: u32,
    /// Height of the clips. `None`: the screen's.
    #[serde(deserialize_with = "number_or_native")]
    pub resolution: Option<u32>,
    /// `None`: Rollback chooses.
    #[serde(deserialize_with = "number_or_auto")]
    pub fps: Option<u32>,
    /// `None`: the default folder.
    #[serde(deserialize_with = "folder")]
    pub folder: Option<PathBuf>,
    /// Only checked here: the services read it by themselves.
    #[serde(deserialize_with = "number_or_auto")]
    #[allow(dead_code)]
    pub max_space: Option<u32>,
    /// `None`: whatever Windows uses.
    #[serde(deserialize_with = "device")]
    pub sound_device: Option<String>,
    #[serde(deserialize_with = "device")]
    pub microphone_device: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            shortcut: Shortcut::default(),
            clip_seconds: 300,
            resolution: None,
            fps: None,
            folder: None,
            max_space: None,
            sound_device: None,
            microphone_device: None,
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum NumberOrWord {
    Number(u32),
    Word(String),
}

fn number_or<'de, D: Deserializer<'de>>(input: D, word: &str) -> Result<Option<u32>, D::Error> {
    let expected = || D::Error::custom(format!("expected \"{word}\" or a whole number above zero"));
    match NumberOrWord::deserialize(input).map_err(|_| expected())? {
        NumberOrWord::Number(number) if number > 0 => Ok(Some(number)),
        NumberOrWord::Word(text) if text.eq_ignore_ascii_case(word) => Ok(None),
        _ => Err(expected()),
    }
}

fn number_or_native<'de, D: Deserializer<'de>>(input: D) -> Result<Option<u32>, D::Error> {
    number_or(input, "native")
}

fn number_or_auto<'de, D: Deserializer<'de>>(input: D) -> Result<Option<u32>, D::Error> {
    number_or(input, "auto")
}

fn folder<'de, D: Deserializer<'de>>(input: D) -> Result<Option<PathBuf>, D::Error> {
    let folder = PathBuf::from(String::deserialize(input)?.trim());
    if folder.as_os_str().is_empty() {
        return Ok(None);
    }
    if !folder.is_absolute() {
        return Err(D::Error::custom("expected a full path, such as 'D:\\Clips'"));
    }
    Ok(Some(folder))
}

fn device<'de, D: Deserializer<'de>>(input: D) -> Result<Option<String>, D::Error> {
    let id = String::deserialize(input)?.trim().to_owned();
    if id.contains('\0') {
        return Err(D::Error::custom("expected the identifier of a sound device"));
    }
    Ok(Some(id).filter(|id| !id.is_empty()))
}

impl Config {
    pub fn parse(text: &str) -> Result<Self> {
        let mut config: Self = toml::from_str(text)?;
        if config.clip_seconds < MIN_CLIP_SECONDS {
            log::warn!("clip_seconds is {}, using the minimum of {MIN_CLIP_SECONDS}", config.clip_seconds);
            config.clip_seconds = MIN_CLIP_SECONDS;
        }
        Ok(config)
    }

    pub fn clip_length(&self) -> Duration {
        Duration::from_secs(self.clip_seconds.into())
    }
}

pub struct ConfigFile {
    path: PathBuf,
    modified: Option<SystemTime>,
}

impl ConfigFile {
    /// Creates the file with the default values if there is none.
    pub fn open(path: PathBuf) -> Result<Self> {
        if !path.exists() {
            fs::write(&path, DEFAULT_FILE).with_context(|| format!("creating {}", path.display()))?;
        }
        Ok(Self { path, modified: None })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The settings, if the file changed since the last call.
    pub fn changed(&mut self) -> Option<Result<Config>> {
        // An editor may replace the file: when it is missing, the next call sees the new one.
        let modified = fs::metadata(&self.path).and_then(|data| data.modified()).ok()?;
        if self.modified == Some(modified) {
            return None;
        }
        let text = match fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(error) => {
                log::debug!("{} cannot be read yet: {error}", self.path.display());
                return None;
            }
        };
        self.modified = Some(modified);
        Some(Config::parse(&text).with_context(|| format!("reading {}", self.path.display())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_file_holds_the_default_values() {
        assert_eq!(Config::parse(DEFAULT_FILE).unwrap(), Config::default());
        assert_eq!(Config::parse("").unwrap(), Config::default());
    }

    #[test]
    fn values_are_read() {
        let text = "shortcut = \"Ctrl+F9\"\nclip_seconds = 5\nresolution = 1080\nfps = 120\nfolder = 'D:\\Clips'\nsound_device = '{0.0}'";
        let config = Config::parse(text).unwrap();
        assert_eq!(config.shortcut, "ctrl+f9".parse().unwrap());
        assert_eq!((config.clip_seconds, config.resolution, config.fps), (MIN_CLIP_SECONDS, Some(1080), Some(120)));
        assert_eq!(config.folder, Some(PathBuf::from("D:\\Clips")));
        assert_eq!((config.sound_device.as_deref(), config.microphone_device), (Some("{0.0}"), None));
    }

    #[test]
    fn mistakes_are_reported() {
        for text in [
            "fps = 0",
            "fps = \"fast\"",
            "resolution = -1",
            "shortcut = \"F99\"",
            "codec = \"av1\"",
            "folder = 'Clips'",
            "fps =",
        ] {
            assert!(Config::parse(text).is_err(), "{text}");
        }
    }
}
