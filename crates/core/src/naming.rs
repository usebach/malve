//! Turns the file name template into a free path.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Local};

/// Fills in `{date}` and `{time}`, removes characters no file system accepts,
/// and never returns a path that already exists.
pub fn clip_path(folder: &Path, template: &str, now: DateTime<Local>) -> PathBuf {
    let name = template
        .replace("{date}", &now.format("%Y-%m-%d").to_string())
        .replace("{time}", &now.format("%H-%M-%S").to_string());
    let name: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '-',
            c if c.is_control() => '-',
            c => c,
        })
        .take(180)
        .collect();
    let name = name.trim_matches([' ', '.']);
    let name = if name.is_empty() { "Malve clip" } else { name };

    let mut path = folder.join(format!("{name}.mp4"));
    let mut number = 2;
    while path.exists() {
        path = folder.join(format!("{name} ({number}).mp4"));
        number += 1;
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn fills_placeholders_and_removes_separators() {
        let now = Local.with_ymd_and_hms(2026, 3, 4, 5, 6, 7).unwrap();
        let path = clip_path(Path::new("nowhere"), "..\\a:{date} {time}", now);
        assert_eq!(path.file_name().unwrap(), "-a-2026-03-04 05-06-07.mp4");
        assert_eq!(path.parent().unwrap(), Path::new("nowhere"));
    }

    #[test]
    fn falls_back_when_nothing_is_left() {
        let path = clip_path(Path::new("nowhere"), " . ", Local::now());
        assert_eq!(path.file_name().unwrap(), "Malve clip.mp4");
    }
}
