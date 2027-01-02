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

# The height of clips, which stops at the screen's, or \"native\" for the screen's own. The shape
# of the picture never changes.
resolution = 1080

# Any number up to 120, or to the refresh rate of the screen if it is lower.
fps = 60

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

# The volume of Rollback's own sounds, from 0 to 100.
alert_volume = 25

# true: the last minutes wait on the disk of Windows instead of in memory, which allows longer clips.
# The disk then works all the time. If it is too full or too slow, the memory takes over.
buffer_on_disk = false
";

const FPS_COMMENT: &str = "# Any number up to 120, or to the refresh rate of the screen if it is lower.\n";

/// What the default file held before 1080, 60 and a volume of 25: a comment, the value nobody chose, and what
/// replaces both. Past this change, the same value is a choice and stays.
const OLD_DEFAULTS: [[&str; 4]; 5] = [
    [
        "# \"native\", or a lower height such as 1080. The shape of the picture never changes.\n",
        "resolution = \"native\"",
        "# The height of clips, which stops at the screen's, or \"native\" for the screen's own. The shape\n\
         # of the picture never changes.\n",
        "resolution = 1080",
    ],
    [
        "# \"auto\" follows the screen without exceeding 120. Or any number up to its refresh rate.\n",
        "fps = \"auto\"",
        FPS_COMMENT,
        "fps = 60",
    ],
    ["# \"auto\", or any number up to the refresh rate of the screen.\n", "fps = \"auto\"", FPS_COMMENT, "fps = 60"],
    // Before the limit of 120. The value itself stays.
    ["# Any number, up to the refresh rate of the screen.\n", "fps = 60", FPS_COMMENT, "fps = 60"],
    [
        "# How loud Rollback's own sounds are, from 0 to 100.\n",
        "alert_volume = 50",
        "# The volume of Rollback's own sounds, from 0 to 100.\n",
        "alert_volume = 25",
    ],
];

pub const MIN_CLIP_SECONDS: u32 = 15;
const DEFAULT_HEIGHT: u32 = 1080;
const DEFAULT_FPS: u32 = 60;
pub const DEFAULT_ALERT_VOLUME: u32 = 25;

/// Past it, encoders refuse pictures on the best graphics cards of today, and clips get heavy for a
/// difference that few screens show. `services` holds the same one.
const MAX_FPS: u32 = 120;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub shortcut: Shortcut,
    pub clip_seconds: u32,
    /// The most for the height of the clips. `None`: the screen's.
    #[serde(deserialize_with = "resolution")]
    pub resolution: Option<u32>,
    /// The most, too.
    #[serde(deserialize_with = "fps")]
    pub fps: u32,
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
    /// From 0 to 100.
    pub alert_volume: u32,
    pub buffer_on_disk: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            shortcut: Shortcut::default(),
            clip_seconds: 300,
            resolution: Some(DEFAULT_HEIGHT),
            fps: DEFAULT_FPS,
            folder: None,
            max_space: None,
            sound_device: None,
            microphone_device: None,
            alert_volume: DEFAULT_ALERT_VOLUME,
            buffer_on_disk: false,
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum NumberOrWord {
    Number(u32),
    Word(String),
}

/// `words`: the ones accepted instead of a number, with their meaning.
fn number_or<'de, D: Deserializer<'de>>(input: D, words: &[(&str, Option<u32>)]) -> Result<Option<u32>, D::Error> {
    let expected = || D::Error::custom(format!("expected \"{}\" or a whole number above zero", words[0].0));
    match NumberOrWord::deserialize(input).map_err(|_| expected())? {
        NumberOrWord::Number(number) if number > 0 => Ok(Some(number)),
        NumberOrWord::Number(_) => Err(expected()),
        NumberOrWord::Word(text) => {
            let meaning = words.iter().find(|(word, _)| text.eq_ignore_ascii_case(word));
            meaning.map(|(_, number)| *number).ok_or_else(expected)
        }
    }
}

fn resolution<'de, D: Deserializer<'de>>(input: D) -> Result<Option<u32>, D::Error> {
    number_or(input, &[("native", None), ("auto", Some(DEFAULT_HEIGHT))])
}

fn fps<'de, D: Deserializer<'de>>(input: D) -> Result<u32, D::Error> {
    Ok(number_or(input, &[("auto", None)])?.unwrap_or(DEFAULT_FPS))
}

fn number_or_auto<'de, D: Deserializer<'de>>(input: D) -> Result<Option<u32>, D::Error> {
    number_or(input, &[("auto", None)])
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
        if config.fps > MAX_FPS {
            log::warn!("fps is {}, using the maximum of {MAX_FPS}", config.fps);
            config.fps = MAX_FPS;
        }
        config.alert_volume = config.alert_volume.min(100);
        Ok(config)
    }

    pub fn clip_length(&self) -> Duration {
        Duration::from_secs(self.clip_seconds.into())
    }
}

/// The file with the defaults of today, if it still holds the ones of before.
fn with_new_defaults(text: &str) -> Option<String> {
    let mut new = text.replace("\r\n", "\n");
    let before = new.clone();
    for [comment, value, new_comment, new_value] in OLD_DEFAULTS {
        new = new.replace(&format!("{comment}{value}\n"), &format!("{new_comment}{new_value}\n"));
        // Another value was a choice. Without the old comment, going back to "native" is one too.
        new = new.replace(comment, new_comment);
    }
    (new != before).then_some(new)
}

fn renew(path: &Path) -> Result<()> {
    if let Some(new) = with_new_defaults(&fs::read_to_string(path)?) {
        let part = path.with_extension("toml.part");
        fs::write(&part, new)?;
        fs::rename(&part, path)?;
        log::info!("Settings moved to the new defaults, choices kept");
    }
    Ok(())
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
        } else if let Err(error) = renew(&path) {
            log::warn!("The settings keep their old defaults: {error:#}");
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
        assert_eq!((config.clip_seconds, config.resolution, config.fps), (MIN_CLIP_SECONDS, Some(1080), 120));
        assert_eq!(config.folder, Some(PathBuf::from("D:\\Clips")));
        // A file from before this setting.
        assert_eq!(config.alert_volume, DEFAULT_ALERT_VOLUME);
        assert_eq!(Config::parse("alert_volume = 0").unwrap().alert_volume, 0);
        assert_eq!(Config::parse("alert_volume = 300").unwrap().alert_volume, 100);
        assert_eq!((config.sound_device.as_deref(), config.microphone_device), (Some("{0.0}"), None));
    }

    #[test]
    fn words_are_read() {
        let read = |text| Config::parse(text).map(|config| (config.resolution, config.fps)).unwrap();
        assert_eq!(read("resolution = \"native\"\nfps = 90"), (None, 90));
        // Files written when more was allowed.
        assert_eq!(read("resolution = \"native\"\nfps = 240"), (None, MAX_FPS));
        assert_eq!(read("resolution = \"auto\"\nfps = \"auto\""), (Some(1080), 60));
    }

    #[test]
    fn old_defaults_move_to_the_new_ones_once() {
        let [height, rate, older_rate, before_limit, volume] = OLD_DEFAULTS;
        let file = |rate: [&str; 4], height_value: &str, rate_value: &str| {
            format!("clip_seconds = 60\n\n{}{height_value}\n\n{}{rate_value}\n\nfolder = ''\n", height[0], rate[0])
        };
        let moved = |text: &str| {
            let new = with_new_defaults(text).unwrap();
            assert_eq!(with_new_defaults(&new), None, "{new}");
            let config = Config::parse(&new).unwrap();
            assert_eq!(config.clip_seconds, 60);
            (config.resolution, config.fps, new)
        };
        for rate in [rate, older_rate, before_limit] {
            let (resolution, fps, new) = moved(&file(rate, height[1], rate[1]));
            assert_eq!((resolution, fps), (Some(1080), 60));
            assert!(
                DEFAULT_FILE
                    .contains(new.trim_start_matches("clip_seconds = 60\n\n").trim_end_matches("folder = ''\n"))
            );
            // What Notepad may leave.
            assert_eq!(moved(&file(rate, height[1], rate[1]).replace('\n', "\r\n")).2, new);
            // Choices.
            let (resolution, fps, new) = moved(&file(rate, "resolution = 720", "fps = 90"));
            assert_eq!((resolution, fps), (Some(720), 90));
            assert_eq!(with_new_defaults(&new.replace("resolution = 720", "resolution = \"native\"")), None);
        }
        for (value, expected) in [(volume[1], DEFAULT_ALERT_VOLUME), ("alert_volume = 80", 80)] {
            let (.., new) = moved(&format!("clip_seconds = 60\n\n{}{value}\n", volume[0]));
            assert_eq!(Config::parse(&new).unwrap().alert_volume, expected);
            // Chosen since then.
            assert_eq!(with_new_defaults(&new.replace(&expected.to_string(), "50")), None);
        }
        assert_eq!(with_new_defaults(DEFAULT_FILE), None);
    }

    #[test]
    fn mistakes_are_reported() {
        for text in [
            "fps = 0",
            "fps = \"fast\"",
            "fps = \"native\"",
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
