//! The process side of things: the global hotkey, a periodic tick, quitting
//! and allowing only one Malve at a time.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use malve_core::hotkey::{Hotkey, Key};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, LPARAM, WPARAM,
};
use windows::Win32::System::Console::SetConsoleCtrlHandler;
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey, UnregisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, KillTimer, MSG, PostThreadMessageW, SetTimer, WM_HOTKEY, WM_QUIT, WM_TIMER,
};
use windows::core::{BOOL, w};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// The save hotkey was pressed.
    Save,
    Tick,
}

static MAIN_THREAD: AtomicU32 = AtomicU32::new(0);

unsafe extern "system" fn on_console_event(_: u32) -> BOOL {
    let thread = MAIN_THREAD.load(Ordering::SeqCst);
    let _ = unsafe { PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
    // Windows ends the process when this returns for a closing console, so
    // give the main thread time to finish saving.
    std::thread::sleep(Duration::from_secs(4));
    true.into()
}

/// Calls `handle` for the hotkey and on every tick until it returns `false`
/// or the user presses Ctrl+C.
///
/// `RegisterHotKey` asks Windows to tell us about one key combination. It is
/// not a keyboard hook: Malve never sees any other input.
pub fn run_event_loop(
    hotkey: Hotkey,
    tick: Duration,
    mut handle: impl FnMut(Event) -> bool,
) -> Result<(), String> {
    let mut modifiers = MOD_NOREPEAT;
    for (on, flag) in [
        (hotkey.ctrl, MOD_CONTROL),
        (hotkey.alt, MOD_ALT),
        (hotkey.shift, MOD_SHIFT),
        (hotkey.meta, MOD_WIN),
    ] {
        if on {
            modifiers |= flag;
        }
    }
    let key = match hotkey.key {
        Key::Char(c) => u32::from(c),
        // VK_F1 is 0x70 and the rest follow.
        Key::Function(n) => 0x6f + u32::from(n),
    };
    unsafe { RegisterHotKey(None, 1, modifiers, key) }.map_err(|_| {
        format!("{hotkey} is already used by another program. Choose another in the config file.")
    })?;

    MAIN_THREAD.store(unsafe { GetCurrentThreadId() }, Ordering::SeqCst);
    // Without a handler Ctrl+C would end the process on the spot.
    let _ = unsafe { SetConsoleCtrlHandler(Some(on_console_event), true) };
    let milliseconds = u32::try_from(tick.as_millis()).unwrap_or(u32::MAX);
    let timer = unsafe { SetTimer(None, 0, milliseconds, None) };

    let mut message = MSG::default();
    // Zero means WM_QUIT, negative an error.
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
        let event = match message.message {
            WM_HOTKEY => Event::Save,
            WM_TIMER => Event::Tick,
            _ => continue,
        };
        if !handle(event) {
            break;
        }
    }

    unsafe {
        let _ = KillTimer(None, timer);
        let _ = UnregisterHotKey(None, 1);
    }
    Ok(())
}

/// Held for as long as this process is the one recording.
pub struct SingleInstance(HANDLE);

impl SingleInstance {
    pub fn acquire() -> Result<Self, String> {
        let handle = unsafe { CreateMutexW(None, false, w!("Local\\Malve.Recorder")) }
            .map_err(|e| format!("Could not check for a running Malve: {e}"))?;
        let existed = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        let this = Self(handle);
        if existed {
            return Err("Malve is already running.".into());
        }
        Ok(this)
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}
