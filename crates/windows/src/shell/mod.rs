//! The process side of the background program: global hotkeys, the tray icon,
//! notifications, requests from the interface and a periodic tick, all
//! delivered on one thread.

mod icon;
mod tray;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use malve_core::hotkey::{Hotkey, Key};
use malve_core::ipc::{Reply, Request};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::System::Console::SetConsoleCtrlHandler;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey, UnregisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, w};

pub use tray::{MenuLabels, TrayCommand};

use crate::pipe;

const TRAY_MESSAGE: u32 = WM_APP + 1;
const REQUEST_MESSAGE: u32 = WM_APP + 2;
const QUIT_MESSAGE: u32 = WM_APP + 3;

/// What a hotkey stands for, in the order they are registered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Save,
    ToggleRecording,
    Menu,
}

const ACTIONS: [Action; 3] = [Action::Save, Action::ToggleRecording, Action::Menu];

#[derive(Debug)]
pub enum Event {
    Hotkey(Action),
    Tick,
    Tray(TrayCommand),
    /// From the interface. Send exactly one reply.
    Request(Request, Sender<Reply>),
}

type Incoming = (Request, Sender<Reply>);

/// The window the background program receives its messages with, needed so
/// the console handler, on another thread, can reach it.
static WINDOW: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    /// Tray clicks seen by the window procedure, handled by the loop.
    static CLICKS: RefCell<VecDeque<u32>> = const { RefCell::new(VecDeque::new()) };
}

fn post(message: u32) {
    let window = HWND(WINDOW.load(Ordering::SeqCst) as *mut _);
    let _ = unsafe { PostMessageW(Some(window), message, WPARAM(0), LPARAM(0)) };
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        TRAY_MESSAGE => {
            let mouse = lparam.0 as u32;
            if mouse == WM_LBUTTONUP || mouse == WM_RBUTTONUP {
                CLICKS.with_borrow_mut(|clicks| clicks.push_back(mouse));
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

unsafe extern "system" fn on_console_event(_: u32) -> BOOL {
    post(QUIT_MESSAGE);
    // Windows ends the process when this returns for a closing console, so
    // give the main thread time to finish saving.
    std::thread::sleep(Duration::from_secs(4));
    true.into()
}

fn register(hotkeys: &[Hotkey; 3]) -> Result<(), String> {
    for (id, hotkey) in (1..).zip(hotkeys) {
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
        if unsafe { RegisterHotKey(None, id, modifiers, key) }.is_err() {
            return Err(format!(
                "{hotkey} is already used by another program. Choose another in the settings."
            ));
        }
    }
    Ok(())
}

fn unregister() {
    for id in 1..=ACTIONS.len() as i32 {
        let _ = unsafe { UnregisterHotKey(None, id) };
    }
}

/// `RegisterHotKey` asks Windows to tell us about single key combinations. It
/// is not a keyboard hook: Malve never sees any other input.
pub struct Shell {
    window: HWND,
    tray: tray::Tray,
    requests: Receiver<Incoming>,
}

impl Shell {
    pub fn new() -> Result<Self, String> {
        let fail = |e: windows::core::Error| format!("Could not set up Malve: {}", e.message());
        let window = unsafe {
            let instance = GetModuleHandleW(None).map_err(fail)?;
            let class = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: instance.into(),
                lpszClassName: w!("MalveRecorder"),
                ..Default::default()
            };
            RegisterClassW(&class);
            // Never shown. A real window, so the tray menu can take focus.
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                class.lpszClassName,
                w!("Malve"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(class.hInstance),
                None,
            )
            .map_err(fail)?
        };
        WINDOW.store(window.0 as isize, Ordering::SeqCst);

        let (sender, requests) = mpsc::channel::<Incoming>();
        pipe::serve(move |request| {
            let (reply, answer) = mpsc::channel();
            sender.send((request, reply)).ok()?;
            post(REQUEST_MESSAGE);
            answer.recv_timeout(Duration::from_secs(30)).ok()
        })?;
        Ok(Self {
            window,
            tray: tray::Tray::new(window, TRAY_MESSAGE),
            requests,
        })
    }

    /// Replaces all hotkeys. If one is taken, none are left registered.
    pub fn set_hotkeys(&self, hotkeys: &[Hotkey; 3]) -> Result<(), String> {
        unregister();
        register(hotkeys).inspect_err(|_| unregister())
    }

    /// Makes this program the foreground one. Only allowed right after the
    /// user pressed one of its hotkeys, and needed to hand the focus on to a
    /// menu that appears a moment later, after the keys are released.
    pub fn take_foreground(&self) {
        let _ = unsafe { SetForegroundWindow(self.window) };
    }

    pub fn notify(&self, title: &str, text: &str) {
        self.tray.notify(title, text);
    }

    pub fn set_recording(&mut self, recording: bool) {
        self.tray.set_recording(recording);
    }

    pub fn set_menu_labels(&mut self, labels: MenuLabels) {
        self.tray.labels = labels;
    }

    /// Calls `handle` for everything that happens until it returns `false`
    /// or the user presses Ctrl+C.
    pub fn run(
        &mut self,
        tick: Duration,
        mut handle: impl FnMut(&mut Self, Event) -> bool,
    ) -> Result<(), String> {
        // Without a handler Ctrl+C would end the process on the spot.
        let _ = unsafe { SetConsoleCtrlHandler(Some(on_console_event), true) };
        let milliseconds = u32::try_from(tick.as_millis()).unwrap_or(u32::MAX);
        let timer = unsafe { SetTimer(None, 0, milliseconds, None) };

        let mut message = MSG::default();
        let mut running = true;
        // Zero means WM_QUIT, negative an error.
        while running && unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
            match message.message {
                WM_HOTKEY => {
                    let action = message.wParam.0.checked_sub(1).and_then(|i| ACTIONS.get(i));
                    if let Some(&action) = action {
                        running = handle(self, Event::Hotkey(action));
                    }
                }
                WM_TIMER => running = handle(self, Event::Tick),
                QUIT_MESSAGE => running = false,
                _ => {
                    let _ = unsafe { DispatchMessageW(&message) };
                }
            }
            while running && let Ok((request, reply)) = self.requests.try_recv() {
                running = handle(self, Event::Request(request, reply));
            }
            while running && let Some(click) = CLICKS.with_borrow_mut(VecDeque::pop_front) {
                let command = if click == WM_LBUTTONUP {
                    Some(TrayCommand::Open)
                } else {
                    self.tray.menu()
                };
                if let Some(command) = command {
                    running = handle(self, Event::Tray(command));
                }
            }
        }
        unsafe {
            let _ = KillTimer(None, timer);
        }
        unregister();
        Ok(())
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        self.tray.remove();
        let _ = unsafe { DestroyWindow(self.window) };
    }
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
