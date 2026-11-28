//! Everything the interface needs from the operating system, in one place.

use std::path::Path;

#[cfg(windows)]
pub use windows_impl::*;

#[cfg(not(windows))]
pub use fallback::*;

/// A decoded preview picture, four bytes per pixel in BGRA order.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

#[cfg(windows)]
mod windows_impl {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    use malve_core::ipc::{Reply, Request};

    use super::{Path, Picture};

    pub use malve_windows::{
        focus_own_windows, hide_own_windows_from_capture, keep_own_windows_on_top, open, recycle,
        show_in_folder, system_language_is_german,
    };

    pub fn has_focus() -> bool {
        malve_windows::is_foreground(std::process::id())
    }

    pub fn init() {
        malve_windows::init();
    }

    pub fn send(request: Request) -> Result<Reply, String> {
        malve_windows::send(request)
    }

    pub fn thumbnail(path: &Path, width: u32) -> Option<Picture> {
        let t = malve_windows::thumbnail(path, width)?;
        Some(Picture {
            width: t.width,
            height: t.height,
            bgra: t.bgra,
        })
    }

    /// Names of the displays, in the order the config file counts them.
    pub fn displays() -> Vec<String> {
        malve_windows::displays()
            .unwrap_or_default()
            .iter()
            .map(|d| format!("{}×{}", d.width, d.height))
            .collect()
    }

    /// Starts the background program without a console window.
    pub fn start_recorder(config: &Path) -> Result<(), String> {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let program = std::env::current_exe()
            .map_err(|e| format!("Could not find Malve: {e}"))?
            .with_file_name("malve.exe");
        Command::new(&program)
            .arg("--config")
            .arg(config)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map(drop)
            .map_err(|e| format!("Could not start {}: {e}", program.display()))
    }
}

#[cfg(not(windows))]
mod fallback {
    use malve_core::ipc::{Reply, Request};

    use super::{Path, Picture};

    const UNSUPPORTED: &str = "Malve only works on Windows so far.";

    pub fn init() {}
    pub fn send(_: Request) -> Result<Reply, String> {
        Err(UNSUPPORTED.into())
    }
    pub fn thumbnail(_: &Path, _: u32) -> Option<Picture> {
        None
    }
    pub fn displays() -> Vec<String> {
        Vec::new()
    }
    pub fn start_recorder(_: &Path) -> Result<(), String> {
        Err(UNSUPPORTED.into())
    }
    pub fn open(_: &Path) -> Result<(), String> {
        Err(UNSUPPORTED.into())
    }
    pub fn recycle(_: &Path) -> Result<(), String> {
        Err(UNSUPPORTED.into())
    }
    pub fn show_in_folder(_: &Path) -> Result<(), String> {
        Err(UNSUPPORTED.into())
    }
    pub fn system_language_is_german() -> bool {
        false
    }
    pub fn focus_own_windows() {}
    pub fn has_focus() -> bool {
        true
    }
    pub fn hide_own_windows_from_capture() {}
    pub fn keep_own_windows_on_top() {}
}
