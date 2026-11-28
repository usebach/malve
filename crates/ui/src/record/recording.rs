//! Recording into one file, as a panel of its own beside the replay buffer:
//! a large round record button while idle, the running time while recording.

use gpui_kit::component::{ActiveTheme, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use malve_core::ipc::{Request, Status};

use super::RecordPage;
use crate::widgets::{clock, key, muted};

/// The record button's diameter.
const BUTTON: f32 = 88.0;

impl RecordPage {
    /// The round button: a red dot to start, a red square to stop.
    fn record_button(&self, recording: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.texts;
        let red = cx.theme().danger;
        let mark = if recording {
            div().size(px(26.0)).rounded(px(5.0)).bg(red)
        } else {
            div().size(px(34.0)).rounded_full().bg(red)
        };
        let label = if recording {
            t.record_stop
        } else {
            t.record_start
        };
        div()
            .id("record-button")
            .size(px(BUTTON))
            .flex_none()
            .rounded_full()
            .border_2()
            .border_color(if recording {
                red.opacity(0.6)
            } else {
                cx.theme().input
            })
            .bg(cx.theme().background)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|d| d.border_color(red))
            .active(|d| d.opacity(0.8))
            .child(mark)
            .tooltip(move |window, cx| {
                gpui_kit::component::tooltip::Tooltip::new(label).build(window, cx)
            })
            .on_click(
                cx.listener(move |this, _, _, cx| {
                    this.send(Request::Record { on: !recording }, cx)
                }),
            )
    }

    pub(super) fn recording(&self, status: &Status, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        let running = status.recording_seconds;
        let recording = running.is_some();
        let time = div()
            .text_size(px(40.0))
            .line_height(px(44.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if recording {
                cx.theme().foreground
            } else {
                cx.theme().muted_foreground
            })
            .child(clock(running.unwrap_or(0.0)));
        let state = h_flex()
            .gap_2()
            .text_sm()
            .child(div().size_2().rounded_full().bg(if recording {
                cx.theme().danger
            } else {
                cx.theme().input
            }))
            .child(if recording {
                div().child(t.recording_now)
            } else {
                muted(t.record_idle, cx)
            });
        v_flex()
            .flex_1()
            .min_w(px(280.0))
            .p_6()
            .gap_6()
            .items_center()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(if recording {
                cx.theme().danger.opacity(0.45)
            } else {
                cx.theme().border
            })
            .bg(cx.theme().popover)
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .child(div().font_weight(FontWeight::MEDIUM).child(t.record_title))
                    .child(state),
            )
            .child(
                v_flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_4()
                    .child(self.record_button(recording, cx))
                    .child(time)
                    .child(key(self.keys.toggle_recording.clone(), cx)),
            )
    }
}
