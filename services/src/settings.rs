//! Edits `config.toml`, which stays the only place for the settings. The engine reads the file
//! again whenever it changes.

use std::{fs, path::PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use toml_edit::{DocumentMut, Item, value};

use crate::cleanup::GB;

/// The same values as in the engine, for what the file does not say.
const HEIGHT: u32 = 1080;
const FPS: f64 = 60.0;
const MAX_FPS: f64 = 120.0;
const ALERT_VOLUME: u32 = 25;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub shortcut: String,
    pub clip_seconds: u32,
    /// Height of the clips. `None`: the one of the screen.
    pub resolution: Option<u32>,
    pub fps: f64,
    pub folder: Option<PathBuf>,
    /// Bytes. `None`: Rollback chooses.
    pub max_space: Option<u64>,
    /// Identifiers of Windows.
    pub sound_device: Option<String>,
    pub microphone_device: Option<String>,
    /// Of Rollback's own sounds, from 0 to 100.
    pub alert_volume: u32,
    /// The last minutes wait on the disk instead of in memory.
    pub buffer_on_disk: bool,
}

/// One change, as asked by the interface.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "key", content = "value", rename_all = "camelCase")]
pub enum Change {
    Shortcut(String),
    ClipSeconds(u32),
    Resolution(Option<u32>),
    Fps(f64),
    /// Bytes.
    MaxSpace(Option<u64>),
    SoundDevice(Option<String>),
    MicrophoneDevice(Option<String>),
    AlertVolume(u32),
    BufferOnDisk(bool),
    /// Needs more than a new value: see `folder.change`.
    #[serde(skip)]
    Folder(Option<PathBuf>),
}

pub struct SettingsFile {
    path: PathBuf,
}

impl SettingsFile {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    fn document(&self) -> Result<DocumentMut> {
        let text = match fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(error).with_context(|| format!("reading {}", self.path.display())),
        };
        text.parse().with_context(|| format!("reading {}", self.path.display()))
    }

    /// Whatever is absent or not understood takes its default value, as in the engine.
    pub fn read(&self) -> Settings {
        let document = self.document().unwrap_or_else(|error| {
            log::warn!("{error:#}");
            DocumentMut::new()
        });
        let get = |key: &str| document.get(key);
        let whole = |key| get(key).and_then(Item::as_integer).and_then(|number| u32::try_from(number).ok());
        let number = |key| {
            let item = get(key)?;
            item.as_float().or_else(|| item.as_integer().map(|number| number as f64)).filter(|number| *number > 0.0)
        };
        let text = |key| get(key).and_then(Item::as_str).map(str::trim).filter(|text| !text.is_empty());
        Settings {
            shortcut: text("shortcut").unwrap_or("F8").to_owned(),
            clip_seconds: whole("clip_seconds").unwrap_or(300),
            resolution: match text("resolution") {
                Some(word) if word.eq_ignore_ascii_case("native") => None,
                _ => Some(whole("resolution").unwrap_or(HEIGHT)),
            },
            fps: number("fps").unwrap_or(FPS).min(MAX_FPS),
            folder: text("folder").map(PathBuf::from),
            max_space: number("max_space").map(|size| (size * GB as f64) as u64),
            sound_device: text("sound_device").map(str::to_owned),
            microphone_device: text("microphone_device").map(str::to_owned),
            alert_volume: whole("alert_volume").unwrap_or(ALERT_VOLUME).min(100),
            buffer_on_disk: get("buffer_on_disk").and_then(Item::as_bool).unwrap_or(false),
        }
    }

    /// `check` is the engine's own reading: a file that it refuses is never written.
    pub fn write(&self, change: &Change, check: impl FnOnce(&str) -> Result<()>) -> Result<()> {
        let mut document = self.document()?;
        let (key, new) = match change {
            Change::Shortcut(shortcut) => ("shortcut", value(shortcut)),
            Change::ClipSeconds(length) => ("clip_seconds", value(i64::from(*length))),
            Change::Resolution(height) => ("resolution", height.map_or(value("native"), |h| value(i64::from(h)))),
            Change::Fps(fps) if fps.fract() == 0.0 => ("fps", value(*fps as i64)),
            Change::Fps(fps) => ("fps", value(*fps)),
            Change::MaxSpace(size) => ("max_space", size.map_or(value("auto"), |s| value((s / GB).max(1) as i64))),
            // Empty: follow Windows.
            Change::SoundDevice(id) => ("sound_device", value(id.as_deref().unwrap_or_default())),
            Change::MicrophoneDevice(id) => ("microphone_device", value(id.as_deref().unwrap_or_default())),
            Change::AlertVolume(volume) => ("alert_volume", value(i64::from(*volume))),
            Change::BufferOnDisk(on) => ("buffer_on_disk", value(*on)),
            Change::Folder(None) => ("folder", value("")),
            Change::Folder(Some(folder)) => {
                let Some(folder) = folder.to_str() else { bail!("path that is not text: {}", folder.display()) };
                ("folder", value(folder))
            }
        };
        match document.get_mut(key) {
            // Keeps the comments around the value.
            Some(item) => match (item.as_value_mut(), new.into_value()) {
                (Some(old), Ok(mut new)) => {
                    *new.decor_mut() = old.decor().clone();
                    *old = new;
                }
                _ => bail!("{key} is not a value in {}", self.path.display()),
            },
            None => document[key] = new,
        }
        let text = document.to_string();
        check(&text)?;
        // The engine never sees a half-written file.
        let part = self.path.with_extension("toml.part");
        fs::write(&part, text)?;
        fs::rename(&part, &self.path).with_context(|| format!("writing {}", self.path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;

    #[test]
    fn a_change_keeps_the_rest_of_the_file() {
        let folder = Folder::new("settings");
        let path = folder.join("config.toml");
        fs::write(&path, "# A key.\nshortcut = \"F8\" # mine\n\n# Long.\nclip_seconds = 300\nfps = \"auto\"\n")
            .unwrap();
        let file = SettingsFile::new(path.clone());
        let write = |change| file.write(&change, |_| Ok(())).unwrap();
        write(Change::ClipSeconds(60));
        write(Change::Shortcut("Ctrl+F9".into()));
        write(Change::Fps(82.5));
        write(Change::MaxSpace(Some(100 * GB)));
        write(Change::Folder(Some(r"D:\Clips".into())));
        write(Change::SoundDevice(Some("{0.0.0}.{a}".into())));
        write(Change::MicrophoneDevice(None));
        assert_eq!(file.read().alert_volume, ALERT_VOLUME);
        write(Change::AlertVolume(0));
        assert!(!file.read().buffer_on_disk);
        write(Change::BufferOnDisk(true));
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# A key.\nshortcut = \"Ctrl+F9\" # mine\n\n# Long.\nclip_seconds = 60\n"), "{text}");
        let expected = Settings {
            shortcut: "Ctrl+F9".into(),
            clip_seconds: 60,
            resolution: Some(1080),
            fps: 82.5,
            folder: Some(r"D:\Clips".into()),
            max_space: Some(100 * GB),
            sound_device: Some("{0.0.0}.{a}".into()),
            microphone_device: None,
            alert_volume: 0,
            buffer_on_disk: true,
        };
        assert_eq!(file.read(), expected);
        // The engine records no more than its limit.
        write(Change::Fps(240.0));
        assert_eq!(file.read().fps, 120.0);
        write(Change::Fps(60.0));
        write(Change::Resolution(None));
        write(Change::MaxSpace(None));
        write(Change::Folder(None));
        assert_eq!(file.read(), Settings { fps: 60.0, resolution: None, max_space: None, folder: None, ..expected });
    }

    #[test]
    fn what_the_engine_refuses_is_not_written() {
        let folder = Folder::new("settings");
        let file = SettingsFile::new(folder.join("config.toml"));
        assert_eq!((file.read().clip_seconds, file.read().shortcut), (300, "F8".into()));
        assert_eq!((file.read().resolution, file.read().fps), (Some(1080), 60.0));
        assert!(file.write(&Change::Shortcut("F99".into()), |_| bail!("unknown key")).is_err());
        assert!(!folder.join("config.toml").exists());
    }
}
