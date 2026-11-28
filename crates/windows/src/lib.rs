//! Malve on Windows.
//!
//! Frames come from Windows Graphics Capture, are converted to NV12 by the
//! GPU's video processor and encoded by its hardware encoder through Media
//! Foundation. The frames never leave video memory until they are compressed.
//! Nothing is injected into other programs and no input hooks are installed.

#![cfg(windows)]

mod capture;
mod convert;
mod d3d;
mod desktop;
mod encoder;
mod pipe;
mod session;
mod shell;
mod target;

pub use desktop::*;
pub use pipe::send;
pub use session::{Session, Stats};
pub use shell::{Action, Event, MenuLabels, Shell, SingleInstance, TrayCommand};
pub use target::{Display, displays};

/// Makes Windows report real pixel sizes. Call once, before anything else.
pub fn init() {
    use windows::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
    };
    // Fails only if the awareness was already set, which is fine.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}
