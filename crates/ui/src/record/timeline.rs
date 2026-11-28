//! The replay buffer drawn as a strip of time: the chosen length as a row of
//! equal segments, like frames on a film strip, ending at now on the right.
//! The segments that hold footage are lit, so how much is kept, and what "the
//! last 30 seconds" covers, can be seen rather than read.

use gpui_kit::component::{ActiveTheme, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use malve_core::ipc::Status;

use crate::theme;
use crate::widgets::{clock, muted};

/// Segments across the strip, whatever the length, so it always looks the
/// same and only what each segment stands for changes.
pub const SEGMENTS: usize = 60;
const HEIGHT: f32 = 44.0;

/// How many segments, counted from now, hold footage.
pub fn lit(buffered: f64, window: u64) -> usize {
    let share = (buffered / window.max(1) as f64).clamp(0.0, 1.0);
    (share * SEGMENTS as f64).ceil() as usize
}

pub fn timeline(status: &Status, now: &'static str, cx: &App) -> Div {
    let window = status.window_seconds.max(1);
    let lit = lit(status.buffered_seconds, window);
    let on = if status.replay_on {
        theme::live(cx)
    } else {
        cx.theme().muted_foreground
    };
    // Empty time still reads as a strip, a step above the panel.
    let off = cx.theme().input.opacity(0.7);
    let segments = (0..SEGMENTS).map(|index| {
        let kept = index >= SEGMENTS - lit;
        div()
            .flex_1()
            .h_full()
            .rounded(px(3.0))
            .bg(if kept { on } else { off })
    });
    let labels = h_flex()
        .justify_between()
        .child(muted(format!("−{}", clock(window as f64)), cx).text_xs())
        .child(muted(now, cx).text_xs());
    v_flex()
        .gap_2p5()
        .child(h_flex().h(px(HEIGHT)).gap(px(3.0)).children(segments))
        .child(labels)
}

#[cfg(test)]
mod tests {
    // Not `super::*`: GPUI has its own `test` macro.
    use super::{SEGMENTS, lit};

    #[test]
    fn lights_segments_for_the_footage_kept() {
        assert_eq!(lit(0.0, 600), 0);
        assert_eq!(lit(0.1, 600), 1);
        assert_eq!(lit(300.0, 600), SEGMENTS / 2);
        assert_eq!(lit(900.0, 600), SEGMENTS);
        assert_eq!(lit(5.0, 0), SEGMENTS);
    }
}
