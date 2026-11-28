//! Things the interface asks of the Windows desktop.

use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::process::Command;

use windows::Win32::Foundation::{HWND, LPARAM, RECT, SIZE};
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::Graphics::Gdi::{
    BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
    GetObjectW, HBITMAP, ReleaseDC,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::Shell::{
    FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT,
    IShellItemImageFactory, SHCreateItemFromParsingName, SHFILEOPSTRUCTW, SHFileOperationW,
    SIIGBF_BIGGERSIZEOK, SIIGBF_RESIZETOFIT, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, EnumWindows, GetForegroundWindow, GetWindowRect,
    GetWindowThreadProcessId, HWND_TOPMOST, IsWindowVisible, SW_RESTORE, SW_SHOWNORMAL,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow, SetWindowDisplayAffinity,
    SetWindowPos, ShowWindow, WDA_EXCLUDEFROMCAPTURE,
};
use windows::core::{BOOL, PCWSTR, w};

/// The shell, unlike the file system, only understands backslashes, and
/// people write either in the config file.
fn native(path: &Path) -> std::path::PathBuf {
    path.components().collect()
}

fn wide(path: &Path) -> Vec<u16> {
    native(path).as_os_str().encode_wide().chain([0]).collect()
}

/// A picture of a file as Explorer would show it.
pub struct Thumbnail {
    pub width: u32,
    pub height: u32,
    /// Four bytes per pixel: blue, green, red, alpha. Top row first.
    pub bgra: Vec<u8>,
}

/// Asks the Windows thumbnail provider. Slow the first time for a file, so
/// call it off the interface thread.
pub fn thumbnail(path: &Path, width: u32) -> Option<Thumbnail> {
    // Balanced below; an apartment already set up by the caller is fine too.
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let result = read_thumbnail(path, width);
    if com.is_ok() {
        unsafe { CoUninitialize() };
    }
    result
}

fn read_thumbnail(path: &Path, width: u32) -> Option<Thumbnail> {
    let name = wide(path);
    let factory: IShellItemImageFactory =
        unsafe { SHCreateItemFromParsingName(PCWSTR(name.as_ptr()), None) }.ok()?;
    let size = SIZE {
        cx: width as i32,
        cy: width as i32,
    };
    let flags = SIIGBF_RESIZETOFIT | SIIGBF_BIGGERSIZEOK;
    let bitmap = unsafe { factory.GetImage(size, flags) }.ok()?;
    let pixels = bitmap_pixels(bitmap);
    let _ = unsafe { DeleteObject(bitmap.into()) };
    pixels
}

fn bitmap_pixels(bitmap: HBITMAP) -> Option<Thumbnail> {
    let mut info = BITMAP::default();
    let size = size_of::<BITMAP>() as i32;
    if unsafe { GetObjectW(bitmap.into(), size, Some((&raw mut info).cast())) } == 0 {
        return None;
    }
    let (width, height) = (info.bmWidth.max(0), info.bmHeight.abs());
    if width == 0 || height == 0 || width > 4096 || height > 4096 {
        return None;
    }
    let mut format = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // Negative: top row first.
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bgra = vec![0u8; width as usize * height as usize * 4];
    let screen = unsafe { GetDC(None) };
    let lines = unsafe {
        GetDIBits(
            screen,
            bitmap,
            0,
            height as u32,
            Some(bgra.as_mut_ptr().cast()),
            &mut format,
            DIB_RGB_COLORS,
        )
    };
    unsafe { ReleaseDC(None, screen) };
    // Video frames have no transparency, whatever the bitmap says.
    bgra.as_chunks_mut::<4>()
        .0
        .iter_mut()
        .for_each(|p| p[3] = 255);
    (lines == height).then_some(Thumbnail {
        width: width as u32,
        height: height as u32,
        bgra,
    })
}

/// Moves a file to the recycle bin, where it can be brought back.
pub fn recycle(path: &Path) -> Result<(), String> {
    // The list of paths ends with an empty one.
    let mut from = wide(path);
    from.push(0);
    let mut operation = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT).0 as u16,
        ..Default::default()
    };
    let code = unsafe { SHFileOperationW(&mut operation) };
    if code == 0 && !operation.fAnyOperationsAborted.as_bool() {
        Ok(())
    } else {
        Err(format!(
            "Could not move {} to the recycle bin.",
            path.display()
        ))
    }
}

/// Opens a file or folder with the program Windows uses for it.
pub fn open(path: &Path) -> Result<(), String> {
    let file = wide(path);
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(file.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    // Values above 32 mean success.
    if result.0 as usize > 32 {
        Ok(())
    } else {
        Err(format!("Windows could not open {}.", path.display()))
    }
}

/// Opens the folder of a file with the file selected.
pub fn show_in_folder(path: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    // Explorer parses its command line itself: the quotes go inside.
    Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{}\"", native(path).display()))
        .spawn()
        .map(drop)
        .map_err(|e| format!("Could not open Explorer: {e}"))
}

fn own_windows(act: impl FnMut(HWND)) {
    windows_of(std::process::id(), act);
}

fn windows_of(process: u32, mut act: impl FnMut(HWND)) {
    struct Search<'a> {
        process: u32,
        act: &'a mut dyn FnMut(HWND),
    }

    unsafe extern "system" fn visit(window: HWND, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the `Search` below, alive for the whole call.
        let search = unsafe { &mut *(data.0 as *mut Search) };
        let mut owner = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut owner)) };
        if owner == search.process {
            (search.act)(window);
        }
        true.into()
    }

    let mut search = Search {
        process,
        act: &mut act,
    };
    let _ = unsafe { EnumWindows(Some(visit), LPARAM(&raw mut search as isize)) };
}

/// Keeps this program's windows out of recordings, for the menu that opens
/// over a game.
pub fn hide_own_windows_from_capture() {
    own_windows(|window| {
        let _ = unsafe { SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE) };
    });
}

/// The window a program shows: its largest visible one. GPUI also keeps small
/// helper windows, and focusing one of those sends the keys nowhere.
fn main_window(process: u32) -> Option<HWND> {
    let mut best = None;
    let mut largest = 0;
    windows_of(process, |window| {
        let mut area = RECT::default();
        if unsafe { IsWindowVisible(window) }.as_bool()
            && unsafe { GetWindowRect(window, &mut area) }.is_ok()
        {
            let width = i64::from(area.right - area.left);
            let size = width * i64::from(area.bottom - area.top);
            if size > largest {
                largest = size;
                best = Some(window);
            }
        }
    });
    best
}

/// Brings the window of another process to the front.
pub fn focus_process(process: u32) {
    if let Some(window) = main_window(process) {
        let _ = unsafe { ShowWindow(window, SW_RESTORE) };
        let _ = unsafe { SetForegroundWindow(window) };
    }
}

/// Lets another program take the keyboard focus. Only works while this one
/// is in the foreground.
pub fn allow_foreground(process: u32) {
    let _ = unsafe { AllowSetForegroundWindow(process) };
}

/// Whether the foreground window belongs to the given process.
pub fn is_foreground(process: u32) -> bool {
    let mut owner = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut owner)) };
    owner == process
}

/// Puts this program's visible windows above others, including borderless
/// full screen games.
pub fn keep_own_windows_on_top() {
    own_windows(|window| {
        if unsafe { IsWindowVisible(window) }.as_bool() {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            let _ = unsafe { SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, flags) };
        }
    });
}

/// Asks for keyboard focus, which a menu opened by a hotkey needs.
pub fn focus_own_windows() {
    if let Some(window) = main_window(std::process::id()) {
        let _ = unsafe { SetForegroundWindow(window) };
    }
}
pub fn system_language_is_german() -> bool {
    // The low ten bits are the primary language; 7 is German.
    unsafe { GetUserDefaultUILanguage() & 0x3ff == 0x07 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_paths_use_backslashes() {
        assert_eq!(
            native(Path::new("C:/a/b\\c.mp4")),
            Path::new(r"C:\a\b\c.mp4")
        );
        let text = native(Path::new("C:/a/b.mp4"));
        assert!(!text.to_string_lossy().contains('/'));
    }
}
