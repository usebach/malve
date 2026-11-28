//! Finds the display or window to record, and the GPU it is shown by.

use malve_core::media::Source;
use windows::Graphics::Capture::GraphicsCaptureItem;
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter1, IDXGIFactory1};
use windows::Win32::Graphics::Gdi::{HMONITOR, MONITOR_DEFAULTTOPRIMARY, MonitorFromWindow};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextW, IsWindowVisible};
use windows::core::{BOOL, factory};

#[derive(Debug, Clone)]
pub struct Display {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
    pub adapter_name: String,
    monitor: HMONITOR,
    adapter: IDXGIAdapter1,
}

fn wide_to_string(text: &[u16]) -> String {
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..end])
}

/// All displays, the primary one first.
pub fn displays() -> windows::core::Result<Vec<Display>> {
    let mut found = Vec::new();
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1()? };
    // Enumeration ends with an error once the index runs past the last item.
    for a in 0.. {
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(a) }) else {
            break;
        };
        let adapter_name = wide_to_string(&unsafe { adapter.GetDesc1()? }.Description);
        for o in 0.. {
            let Ok(output) = (unsafe { adapter.EnumOutputs(o) }) else {
                break;
            };
            let desc = unsafe { output.GetDesc()? };
            if !desc.AttachedToDesktop.as_bool() {
                continue;
            }
            let area = desc.DesktopCoordinates;
            found.push(Display {
                name: wide_to_string(&desc.DeviceName),
                width: area.right.abs_diff(area.left),
                height: area.bottom.abs_diff(area.top),
                primary: area.left == 0 && area.top == 0,
                adapter_name: adapter_name.clone(),
                monitor: desc.Monitor,
                adapter: adapter.clone(),
            });
        }
    }
    found.sort_by_key(|d| !d.primary);
    Ok(found)
}

pub(crate) struct Target {
    pub item: GraphicsCaptureItem,
    pub adapter: IDXGIAdapter1,
}

pub(crate) fn resolve(source: &Source) -> Result<Target, String> {
    let displays = displays().map_err(|e| format!("Could not list the displays: {e}"))?;
    let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
        .map_err(|e| format!("This version of Windows cannot capture the screen: {e}"))?;
    let (item, display) = match source {
        Source::PrimaryDisplay | Source::Display(_) => {
            let number = match source {
                Source::Display(number) => *number,
                _ => 1,
            };
            let display = number
                .checked_sub(1)
                .and_then(|index| displays.get(index))
                .ok_or(format!("There is no display {number}."))?;
            let item = unsafe { interop.CreateForMonitor(display.monitor) };
            (item, display)
        }
        Source::Window(title) => {
            let window =
                find_window(title).ok_or(format!("No open window is called \"{title}\"."))?;
            let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTOPRIMARY) };
            let display = displays
                .iter()
                .find(|d| d.monitor == monitor)
                .or_else(|| displays.first())
                .ok_or("No display is connected.")?;
            let item = unsafe { interop.CreateForWindow(window) };
            (item, display)
        }
    };
    Ok(Target {
        item: item.map_err(|e| format!("Windows refused to capture the source: {e}"))?,
        adapter: display.adapter.clone(),
    })
}

fn find_window(title: &str) -> Option<HWND> {
    struct Search {
        wanted: String,
        found: Option<HWND>,
    }

    unsafe extern "system" fn visit(window: HWND, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the `Search` below, alive for the whole call.
        let search = unsafe { &mut *(data.0 as *mut Search) };
        let mut text = [0u16; 512];
        let length = unsafe { GetWindowTextW(window, &mut text) };
        let title = String::from_utf16_lossy(&text[..length.max(0) as usize]);
        if unsafe { IsWindowVisible(window) }.as_bool()
            && title.to_lowercase().contains(&search.wanted)
        {
            search.found = Some(window);
            return false.into();
        }
        true.into()
    }

    let mut search = Search {
        wanted: title.to_lowercase(),
        found: None,
    };
    // Stopping early is reported as an error, so the result says nothing.
    let _ = unsafe { EnumWindows(Some(visit), LPARAM(&raw mut search as isize)) };
    search.found
}
