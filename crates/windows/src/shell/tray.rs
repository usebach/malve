//! The notification area icon, its menu and its notifications.

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_RESPECT_QUIET_TIME, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos, HICON, MF_SEPARATOR,
    MF_STRING, SetForegroundWindow, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
};
use windows::core::PCWSTR;

use super::icon;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    Open,
    Save,
    ToggleRecording,
    Quit,
}

/// Menu texts, so the platform needs no knowledge of languages.
#[derive(Debug, Clone)]
pub struct MenuLabels {
    pub open: String,
    pub save: String,
    pub record: String,
    pub quit: String,
}

impl Default for MenuLabels {
    fn default() -> Self {
        Self {
            open: "Open Malve".into(),
            save: "Save clip".into(),
            record: "Start or stop recording".into(),
            quit: "Quit".into(),
        }
    }
}

pub(super) struct Tray {
    data: NOTIFYICONDATAW,
    icon: Option<HICON>,
    recording: bool,
    pub labels: MenuLabels,
}

/// Copies text into a fixed buffer, cut off at a character boundary.
fn fill(target: &mut [u16], text: &str) {
    let mut at = 0;
    for c in text.chars() {
        if at + c.len_utf16() >= target.len() {
            break;
        }
        at += c.encode_utf16(&mut target[at..]).len();
    }
    target[at] = 0;
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

impl Tray {
    pub fn new(window: HWND, message: u32) -> Self {
        let icon = icon::create(false);
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: message,
            hIcon: icon.unwrap_or_default(),
            ..Default::default()
        };
        fill(&mut data.szTip, "Malve");
        // Fails while the taskbar is not there; recording works regardless.
        let _ = unsafe { Shell_NotifyIconW(NIM_ADD, &data) };
        Self {
            data,
            icon,
            recording: false,
            labels: MenuLabels::default(),
        }
    }

    pub fn set_recording(&mut self, recording: bool) {
        if self.recording == recording {
            return;
        }
        self.recording = recording;
        let old = std::mem::replace(&mut self.icon, icon::create(recording));
        self.data.hIcon = self.icon.unwrap_or_default();
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &self.data);
            if let Some(old) = old {
                let _ = DestroyIcon(old);
            }
        }
    }

    pub fn notify(&self, title: &str, text: &str) {
        let mut data = self.data;
        data.uFlags = NIF_INFO;
        // Silent during games when Windows is told not to disturb.
        data.dwInfoFlags = NIIF_RESPECT_QUIET_TIME;
        fill(&mut data.szInfoTitle, title);
        fill(&mut data.szInfo, text);
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
    }

    /// Shows the menu at the pointer and waits for a choice.
    pub fn menu(&self) -> Option<TrayCommand> {
        let entries = [
            (TrayCommand::Open, &self.labels.open),
            (TrayCommand::Save, &self.labels.save),
            (TrayCommand::ToggleRecording, &self.labels.record),
            (TrayCommand::Quit, &self.labels.quit),
        ];
        unsafe {
            let menu = CreatePopupMenu().ok()?;
            for (id, (command, label)) in (1..).zip(&entries) {
                if *command == TrayCommand::Quit {
                    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                }
                let label = wide(label);
                let _ = AppendMenuW(menu, MF_STRING, id, PCWSTR(label.as_ptr()));
            }
            let mut point = POINT::default();
            let _ = GetCursorPos(&mut point);
            // Otherwise the menu stays open when clicking elsewhere.
            let _ = SetForegroundWindow(self.data.hWnd);
            let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
            let chosen = TrackPopupMenu(menu, flags, point.x, point.y, None, self.data.hWnd, None);
            let _ = DestroyMenu(menu);
            let index = usize::try_from(chosen.0).ok()?.checked_sub(1)?;
            entries.get(index).map(|(command, _)| *command)
        }
    }

    pub fn remove(&mut self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data);
            if let Some(icon) = self.icon.take() {
                let _ = DestroyIcon(icon);
            }
        }
    }
}
