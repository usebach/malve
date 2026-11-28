//! The tray icon, drawn at start-up: a mauve ring with a dot that turns red
//! while recording.

use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};

const SIZE: i32 = 32;
const MAUVE: [u8; 3] = [0xb0, 0x7c, 0xc6];
const RED: [u8; 3] = [0xe5, 0x48, 0x4d];

/// BGRA pixels with straight alpha.
fn pixels(recording: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    let centre = (SIZE - 1) as f32 / 2.0;
    for y in 0..SIZE {
        for x in 0..SIZE {
            let distance = (x as f32 - centre).hypot(y as f32 - centre);
            // One pixel of coverage at each edge smooths the circles.
            let ring = (15.5 - distance).clamp(0.0, 1.0) * (distance - 10.0).clamp(0.0, 1.0);
            let dot = (7.0 - distance).clamp(0.0, 1.0);
            let colour = if dot > 0.0 && recording { RED } else { MAUVE };
            let alpha = (ring + dot).min(1.0);
            out.extend_from_slice(&[colour[2], colour[1], colour[0], (alpha * 255.0) as u8]);
        }
    }
    out
}

pub(super) fn create(recording: bool) -> Option<HICON> {
    let colour = pixels(recording);
    // The mask is unused with an alpha channel but must exist.
    let mask = vec![0u8; (SIZE * SIZE / 8) as usize];
    unsafe {
        let colour = CreateBitmap(SIZE, SIZE, 1, 32, Some(colour.as_ptr().cast()));
        let mask = CreateBitmap(SIZE, SIZE, 1, 1, Some(mask.as_ptr().cast()));
        let info = ICONINFO {
            fIcon: true.into(),
            hbmMask: mask,
            hbmColor: colour,
            ..Default::default()
        };
        let icon = CreateIconIndirect(&info).ok();
        let _ = DeleteObject(colour.into());
        let _ = DeleteObject(mask.into());
        icon
    }
}
