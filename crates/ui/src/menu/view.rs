//! What the menu looks like: the buffer at the top, the actions as lines with
//! their keys, the replay length, and the way to the main window.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{ActiveTheme, Disableable, Icon, Sizable, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use malve_core::ipc::{Request, Status};

use super::Menu;
use crate::record::{LENGTHS, length_label};
use crate::theme;
use crate::widgets::{clock, key, mark, muted, switch};

/// What a line of the menu does when chosen.
type Run = fn(&mut Menu, &mut Context<Menu>);

impl Menu {
    /// One action as a line with its key on the right, like a command
    /// palette, so the keys need no separate explanation.
    fn action(
        &self,
        id: &'static str,
        (icon, label): (IconName, String),
        key_cap: &'static str,
        enabled: bool,
        run: Run,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let hover = cx.theme().secondary_hover;
        h_flex()
            .id(id)
            .h(px(36.0))
            .px_2p5()
            .gap_2p5()
            .rounded(px(7.0))
            .text_sm()
            .child(
                Icon::new(icon)
                    .size_4()
                    .text_color(cx.theme().muted_foreground),
            )
            .child(div().flex_1().child(label))
            .child(key(key_cap, cx))
            .map(|d| {
                if enabled {
                    d.cursor_pointer()
                        .hover(|d| d.bg(hover))
                        .on_click(cx.listener(move |this, _, _, cx| run(this, cx)))
                } else {
                    d.opacity(0.4)
                }
            })
    }

    /// The buffered time, the replay switch and the meter.
    fn summary(&self, status: &Status, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        let window = status.window_seconds.max(1) as f64;
        let buffered = status.buffered_seconds.min(window);
        let meter = div()
            .h(px(4.0))
            .rounded_full()
            .bg(cx.theme().input)
            .overflow_hidden()
            .child(
                div()
                    .h_full()
                    .rounded_full()
                    .bg(theme::live(cx))
                    .w(relative((buffered / window).clamp(0.0, 1.0) as f32)),
            );
        let replay = switch("menu-replay", cx)
            .checked(status.replay_on)
            .small()
            .accessibility_label(t.replay_title)
            .on_click(
                cx.listener(|this, on: &bool, _, cx| this.send(Request::Replay { on: *on }, cx)),
            );
        let time = h_flex()
            .items_baseline()
            .gap_1()
            .child(
                div()
                    .text_size(px(22.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(clock(buffered)),
            )
            .child(muted(format!("/ {}", clock(window)), cx).text_xs());
        v_flex()
            .gap_2p5()
            .px_2p5()
            .pt_2()
            .pb_3()
            .child(h_flex().justify_between().child(time).child(replay))
            .child(meter)
    }

    fn controls(&self, status: &Status, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        let any = status.buffered_seconds > 0.0;
        let last = |seconds: u64| format!("{} {}", t.last, length_label(seconds));
        let record = match status.recording_seconds {
            Some(seconds) => (
                IconName::Square,
                format!("{} · {}", t.record_stop, clock(seconds)),
            ),
            None => (IconName::CircleDot, t.record_start.to_string()),
        };
        let save: Run = |this, cx| this.clip(None, cx);
        let save_15: Run = |this, cx| this.clip(Some(15), cx);
        let save_30: Run = |this, cx| this.clip(Some(30), cx);
        let toggle: Run = |this, cx| this.toggle_recording(cx);
        v_flex()
            .gap_0p5()
            .child(self.summary(status, cx))
            .child(self.action(
                "clip",
                (IconName::Scissors, t.save_clip.into()),
                "1",
                any,
                save,
                cx,
            ))
            .child(self.action(
                "clip-15",
                (IconName::Rewind, last(15)),
                "2",
                any,
                save_15,
                cx,
            ))
            .child(self.action(
                "clip-30",
                (IconName::Rewind, last(30)),
                "3",
                any,
                save_30,
                cx,
            ))
            .child(self.action("record", record, "R", true, toggle, cx))
            .child(self.length(status.window_seconds, cx))
    }

    /// The replay length as a stepper, which fits the narrow menu where six
    /// segments would not.
    fn length(&self, seconds: u64, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        let at = LENGTHS
            .iter()
            .position(|&l| l >= seconds)
            .unwrap_or(LENGTHS.len() - 1);
        let step = |id: &'static str, icon: IconName, to: Option<u64>, cx: &mut Context<Self>| {
            Button::new(id)
                .ghost()
                .xsmall()
                .icon(icon)
                .disabled(to.is_none())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(seconds) = to {
                        this.send(Request::Length { seconds }, cx);
                    }
                }))
        };
        let shorter = at.checked_sub(1).map(|i| LENGTHS[i]);
        let longer = LENGTHS.get(at + 1).copied();
        h_flex()
            .mt_2()
            .pt_2()
            .px_2p5()
            .justify_between()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(muted(t.length_title, cx))
            .child(
                h_flex()
                    .gap_1()
                    .child(step("shorter", IconName::ChevronLeft, shorter, cx))
                    .child(
                        div()
                            .min_w(px(56.0))
                            .flex()
                            .justify_center()
                            .text_sm()
                            .child(length_label(seconds)),
                    )
                    .child(step("longer", IconName::ChevronRight, longer, cx)),
            )
    }

    fn header(&self, cx: &App) -> Div {
        h_flex()
            .h(px(40.0))
            .pl_3()
            .pr_1p5()
            .gap_2()
            .child(mark(cx))
            .child(
                div()
                    .flex_1()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Malve"),
            )
            .child(
                Button::new("close-menu")
                    .ghost()
                    .xsmall()
                    .icon(IconName::X)
                    .accessibility_label(self.texts.close)
                    .on_click(|_, _, cx| cx.quit()),
            )
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        let open = |id: &'static str, label: &'static str, page, cx: &mut Context<Self>| {
            Button::new(id)
                .ghost()
                .small()
                .label(label)
                .on_click(cx.listener(move |this, _, _, cx| this.open_window(page, cx)))
        };
        h_flex()
            .h(px(40.0))
            .px_1p5()
            .gap_1()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(open("open-library", t.nav_library, "library", cx))
            .child(open("open-settings", t.nav_settings, "settings", cx))
            .child(div().flex_1())
            .child(
                h_flex()
                    .pr_1p5()
                    .gap_1p5()
                    .child(muted(t.close, cx).text_xs())
                    .child(key("Esc", cx)),
            )
    }
}

impl Render for Menu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.texts;
        let recorder = self.recorder.read(cx);
        let status = recorder.status.clone();
        let error = recorder.error.clone();
        let connecting = recorder.connecting();
        let body = match &status {
            Some(status) => self.controls(status, cx),
            None if connecting => muted(t.connecting, cx).p_2p5(),
            None => muted(t.offline, cx).p_2p5(),
        };
        v_flex()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .size_full()
            .bg(cx.theme().popover)
            .text_color(cx.theme().foreground)
            .font_family(cx.theme().font_family.clone())
            .border_1()
            .border_color(cx.theme().input)
            .child(self.header(cx))
            .children(error.map(|e| {
                div()
                    .px_3()
                    .pb_2()
                    .text_xs()
                    .text_color(cx.theme().danger)
                    .child(e)
            }))
            .child(
                v_flex()
                    .flex_1()
                    .mx_1p5()
                    .mb_1p5()
                    .p_1()
                    .rounded(px(10.0))
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(theme::inset(cx))
                    .child(body),
            )
            .child(self.footer(cx))
    }
}
