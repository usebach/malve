//! The configuration file. Every setting has a sensible default, and the file
//! Malve writes on first start explains each one.

mod quality;
mod save;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

pub use quality::Quality;

use crate::buffer::{Limits, Storage};
use crate::hotkey::Hotkey;
use crate::media::{CaptureOptions, Codec, Source};

const TEMPLATE: &str = include_str!("default.toml");

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub capture: Capture,
    pub video: Video,
    pub replay: Replay,
    pub output: Output,
    pub hotkeys: Hotkeys,
    pub app: App,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Capture {
    pub source: String,
    pub fps: u32,
    pub resolution: String,
    pub cursor: bool,
}

impl Default for Capture {
    fn default() -> Self {
        Self {
            source: "primary".into(),
            fps: 60,
            resolution: "native".into(),
            cursor: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Video {
    pub codec: Codec,
    pub quality: Quality,
    /// Zero lets `quality` decide.
    pub bitrate_mbps: u32,
}

impl Default for Video {
    fn default() -> Self {
        Self {
            codec: Codec::H264,
            quality: Quality::High,
            bitrate_mbps: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StorageKind {
    /// Memory while the footage fits in the memory limit, disk beyond it.
    #[default]
    Auto,
    Memory,
    Disk,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Replay {
    pub seconds: u64,
    pub storage: StorageKind,
    pub memory_limit_mb: usize,
    /// Empty means Malve's own folder.
    pub disk_folder: PathBuf,
}

impl Default for Replay {
    fn default() -> Self {
        Self {
            seconds: 60,
            storage: StorageKind::Auto,
            memory_limit_mb: 512,
            disk_folder: PathBuf::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Output {
    /// Empty means a "Malve" folder in Videos.
    pub folder: PathBuf,
    pub file_name: String,
}

impl Default for Output {
    fn default() -> Self {
        Self {
            folder: PathBuf::new(),
            file_name: "Malve {date} {time}".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Hotkeys {
    pub save_clip: String,
    pub toggle_recording: String,
    pub open_menu: String,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            save_clip: "F8".into(),
            toggle_recording: "Ctrl+F8".into(),
            open_menu: "Shift+F8".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    /// English unless German is chosen. Older files said "auto", which
    /// followed the system; they now get English too.
    #[default]
    #[serde(alias = "auto")]
    En,
    De,
}

impl Language {
    pub fn is_german(self) -> bool {
        self == Language::De
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct App {
    pub language: Language,
}

impl Settings {
    pub fn default_path() -> Option<PathBuf> {
        Some(dirs::config_dir()?.join("Malve").join("config.toml"))
    }

    /// Reads the file, writing the commented default first if there is none.
    pub fn load_or_create(path: &Path) -> Result<Self, String> {
        let shown = path.display();
        if !path.exists() {
            let write = || -> std::io::Result<()> {
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::write(path, TEMPLATE)
            };
            write().map_err(|e| format!("Could not create {shown}: {e}"))?;
        }
        let text = fs::read_to_string(path).map_err(|e| format!("Could not read {shown}: {e}"))?;
        Self::parse(&text).map_err(|e| format!("There is a problem in {shown}:\n{e}"))
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let settings: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        settings.validate()?;
        Ok(settings)
    }

    /// The checks a config file goes through when it is read.
    pub fn check(&self) -> Result<(), String> {
        self.validate()
    }

    fn validate(&self) -> Result<(), String> {
        let check = |ok: bool, message: &str| ok.then_some(()).ok_or(message.to_string());
        check(
            (10..=240).contains(&self.capture.fps),
            "capture.fps must be between 10 and 240.",
        )?;
        check(
            (5..=3600).contains(&self.replay.seconds),
            "replay.seconds must be between 5 and 3600.",
        )?;
        check(
            (64..=16_384).contains(&self.replay.memory_limit_mb),
            "replay.memory_limit_mb must be between 64 and 16384.",
        )?;
        check(
            self.video.bitrate_mbps <= 500,
            "video.bitrate_mbps must be at most 500.",
        )?;
        self.source()?;
        self.height()?;
        self.all_hotkeys()?;
        Ok(())
    }

    fn source(&self) -> Result<Source, String> {
        let text = self.capture.source.trim();
        if text.eq_ignore_ascii_case("primary") {
            return Ok(Source::PrimaryDisplay);
        }
        if let Some(number) = text.strip_prefix("display:")
            && let Ok(number @ 1..) = number.trim().parse()
        {
            return Ok(Source::Display(number));
        }
        if let Some(title) = text.strip_prefix("window:")
            && !title.trim().is_empty()
        {
            return Ok(Source::Window(title.trim().to_string()));
        }
        Err(format!(
            "capture.source \"{text}\" must be \"primary\", \"display:2\" or \"window:Title\"."
        ))
    }

    fn height(&self) -> Result<Option<u32>, String> {
        match self.capture.resolution.trim() {
            "native" => Ok(None),
            "2160p" => Ok(Some(2160)),
            "1440p" => Ok(Some(1440)),
            "1080p" => Ok(Some(1080)),
            "720p" => Ok(Some(720)),
            other => Err(format!(
                "capture.resolution \"{other}\" must be \"native\", \"2160p\", \"1440p\", \"1080p\" or \"720p\"."
            )),
        }
    }

    /// Save, toggle recording and open menu, in that order. They must differ.
    pub fn all_hotkeys(&self) -> Result<[Hotkey; 3], String> {
        let keys = [
            self.hotkeys.save_clip.parse::<Hotkey>()?,
            self.hotkeys.toggle_recording.parse()?,
            self.hotkeys.open_menu.parse()?,
        ];
        if keys[0] == keys[1] || keys[0] == keys[2] || keys[1] == keys[2] {
            return Err("Each action needs its own hotkey.".into());
        }
        Ok(keys)
    }

    pub fn capture_options(&self) -> Result<CaptureOptions, String> {
        Ok(CaptureOptions {
            source: self.source()?,
            fps: self.capture.fps,
            height: self.height()?,
            codec: self.video.codec,
            quality: self.video.quality,
            bitrate_mbps: (self.video.bitrate_mbps > 0).then_some(self.video.bitrate_mbps),
            cursor: self.capture.cursor,
            keyframe_interval: Duration::from_secs(1),
        })
    }

    pub fn limits(&self) -> Limits {
        Limits {
            window: Duration::from_secs(self.replay.seconds),
            memory_bytes: self.replay.memory_limit_mb.saturating_mul(1 << 20),
        }
    }

    /// The most footage the replay buffer may hold, in bytes, before the
    /// picture size is known. "native" counts as 2160p, so the guess errs
    /// towards too much, and the encoder's peaks count as half again above
    /// its average.
    pub fn estimated_footage_bytes(&self) -> u64 {
        let height = self.height().ok().flatten().unwrap_or(2160);
        let width = height * 16 / 9;
        let bits_per_second = match self.video.bitrate_mbps {
            0 => self
                .video
                .quality
                .bitrate(self.video.codec, width, height, self.capture.fps),
            mbps => mbps.saturating_mul(1_000_000),
        };
        u64::from(bits_per_second) * 3 / 2 / 8 * self.replay.seconds
    }

    /// Whether the replay buffer keeps its footage on disk.
    pub fn uses_disk(&self) -> bool {
        match self.replay.storage {
            StorageKind::Memory => false,
            StorageKind::Disk => true,
            StorageKind::Auto => {
                let limit = (self.replay.memory_limit_mb as u64).saturating_mul(1 << 20);
                self.estimated_footage_bytes() > limit
            }
        }
    }

    pub fn storage(&self) -> Result<Storage, String> {
        if !self.uses_disk() {
            return Ok(Storage::Memory);
        }
        let folder = if self.replay.disk_folder.as_os_str().is_empty() {
            dirs::data_local_dir()
                .ok_or("Could not find a folder for the disk buffer.")?
                .join("Malve")
                .join("buffer")
        } else {
            self.replay.disk_folder.clone()
        };
        Ok(Storage::Disk(folder))
    }

    pub fn output_folder(&self) -> Result<PathBuf, String> {
        if !self.output.folder.as_os_str().is_empty() {
            return Ok(self.output.folder.clone());
        }
        let videos = dirs::video_dir().ok_or("Could not find your Videos folder.")?;
        Ok(videos.join("Malve"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_written_file_matches_the_built_in_defaults() {
        let written = Settings::parse(TEMPLATE).unwrap();
        assert_eq!(format!("{written:?}"), format!("{:?}", Settings::default()));
    }

    #[test]
    fn rejects_unknown_keys_and_bad_values() {
        for text in [
            "[capture]\nfsp = 60",
            "[capture]\nfps = 0",
            "[capture]\nsource = \"window:\"",
            "[capture]\nresolution = \"900p\"",
            "[replay]\nseconds = 1",
            "[hotkeys]\nsave_clip = \"S\"",
            "[hotkeys]\nopen_menu = \"F8\"",
        ] {
            assert!(Settings::parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn reads_a_partial_file() {
        let settings = Settings::parse("[capture]\nsource = \"display:2\"").unwrap();
        assert_eq!(settings.source().unwrap(), Source::Display(2));
        assert_eq!(settings.replay.seconds, 60);
    }

    #[test]
    fn automatic_storage_moves_long_buffers_to_disk() {
        let mut settings = Settings::default();
        settings.capture.resolution = "1440p".into();
        settings.replay.seconds = 30;
        assert!(!settings.uses_disk(), "30 s of 1440p60 fits in 512 MB");
        settings.replay.seconds = 600;
        assert!(settings.uses_disk(), "10 min does not");
        settings.replay.storage = StorageKind::Memory;
        assert!(!settings.uses_disk(), "memory chosen by hand stays memory");
    }

    #[test]
    fn older_files_that_followed_the_system_get_english() {
        let settings = Settings::parse("[app]\nlanguage = \"auto\"").unwrap();
        assert_eq!(settings.app.language, Language::En);
        assert!(!settings.app.language.is_german());
    }
}
