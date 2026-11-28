//! The clips on disk: finding them, renaming them and their previews.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use gpui_kit::RenderImage;
use malve_core::mp4;
use smallvec::smallvec;

use crate::platform;

/// Most clips listed, newest first, so a huge folder stays quick.
pub const MAX_CLIPS: usize = 300;
/// Width asked of the thumbnail provider.
const THUMBNAIL_WIDTH: u32 = 640;

#[derive(Debug, Clone, PartialEq)]
pub struct ClipFile {
    pub path: PathBuf,
    pub name: String,
    pub bytes: u64,
    pub modified: SystemTime,
    /// Unknown for files Malve cannot read.
    pub duration: Option<Duration>,
}

/// The newest MP4 file in the folder, without reading any of them. Reads
/// the disk.
pub fn newest(folder: &Path) -> Option<PathBuf> {
    fs::read_dir(folder)
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .path()
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("mp4"))
        })
        .filter_map(|entry| {
            let info = entry.metadata().ok()?;
            if !info.is_file() {
                return None;
            }
            Some((info.modified().ok()?, entry.path()))
        })
        .max_by_key(|(modified, _)| *modified)
        .map(|(_, path)| path)
}

/// The MP4 files in the folder, newest first. Reads the disk.
pub fn scan(folder: &Path) -> Vec<ClipFile> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut found: Vec<(PathBuf, u64, SystemTime)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            let is_mp4 = path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("mp4"));
            let info = entry.metadata().ok()?;
            (is_mp4 && info.is_file()).then(|| {
                let modified = info.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                (path, info.len(), modified)
            })
        })
        .collect();
    found.sort_by_key(|file| std::cmp::Reverse(file.2));
    found.truncate(MAX_CLIPS);
    found
        .into_iter()
        .map(|(path, bytes, modified)| ClipFile {
            name: path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            duration: mp4::probe(&path).ok().map(|movie| movie.duration),
            path,
            bytes,
            modified,
        })
        .collect()
}

/// A preview picture. Slow the first time, so call it in the background.
pub fn preview(path: &Path) -> Option<Arc<RenderImage>> {
    let picture = platform::thumbnail(path, THUMBNAIL_WIDTH)?;
    // GPUI takes the pixels in BGRA order, whatever the type says.
    let image = image::RgbaImage::from_raw(picture.width, picture.height, picture.bgra)?;
    Some(Arc::new(RenderImage::new(smallvec![image::Frame::new(
        image
    )])))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenameError {
    Invalid,
    Taken,
}

/// Where a clip would move to under a new name.
pub fn renamed(path: &Path, name: &str) -> Result<PathBuf, RenameError> {
    let name = name.trim();
    let forbidden = |c: char| c.is_control() || "<>:\"/\\|?*".contains(c);
    if name.is_empty() || name.contains(forbidden) || name.ends_with('.') || name.len() > 180 {
        return Err(RenameError::Invalid);
    }
    let target = path.with_file_name(format!("{name}.mp4"));
    // Changing only upper and lower case is not a clash.
    let same = target.to_string_lossy().to_lowercase() == path.to_string_lossy().to_lowercase();
    if target.exists() && !same {
        return Err(RenameError::Taken);
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_names_that_leave_the_folder() {
        let clip = Path::new("clips/a.mp4");
        for name in ["", "  ", "..", "a/b", r"a\b", "x?", "trailing."] {
            assert_eq!(renamed(clip, name), Err(RenameError::Invalid), "{name:?}");
        }
        assert_eq!(renamed(clip, " Ace "), Ok(PathBuf::from("clips/Ace.mp4")));
    }

    #[test]
    fn scans_only_mp4_files_and_survives_a_missing_folder() {
        let folder = std::env::temp_dir().join(format!("malve-scan-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("a.mp4"), b"not really").unwrap();
        fs::write(folder.join("b.txt"), b"no").unwrap();
        let clips = scan(&folder);
        assert_eq!(clips.len(), 1);
        assert_eq!(newest(&folder), Some(folder.join("a.mp4")));
        assert_eq!((clips[0].name.as_str(), clips[0].duration), ("a", None));
        fs::remove_dir_all(&folder).unwrap();
        assert!(scan(&folder).is_empty());
    }
}
