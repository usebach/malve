//! The record page. It has one job, saving what just happened: the replay
//! buffer as a strip of time with the save buttons under it, recording into
//! one file, and the clip saved last. Figures about memory and frames are left
//! to the recorder's `--stats`, where they help someone measuring.

mod last;
mod timeline;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{ActiveTheme, Disableable, Icon, Sizable, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use malve_core::ipc::{Request, Status};
use malve_core::settings::{Hotkeys, Settings};

use crate::recorder::Recorder;
use crate::text::Texts;
use crate::widgets::{choice, clock, muted, page, page_header, switch};

use last::LastClip;
use timeline::timeline;

/// The buffer lengths offered as buttons. Long ones live on disk, so an
/// hour is as easy to keep as a minute.
pub const LENGTHS: [u64; 6] = [30, 60, 300, 600, 1800, 3600];

pub fn length_label(seconds: u64) -> SharedString {
    match seconds {
        s if s < 60 => format!("{s} s").into(),
        s if s % 3600 == 0 => format!("{} h", s / 3600).into(),
        s if s % 60 == 0 => format!("{} min", s / 60).into(),
        s => format!("{s} s").into(),
    }
}

/// A key combination inside a button, as quiet as a shortcut in a menu.
fn shortcut(text: String) -> Div {
    div().ml_1().text_xs().opacity(0.55).child(text)
}

pub struct RecordPage {
    recorder: Entity<Recorder>,
    config: std::path::PathBuf,
    texts: &'static Texts,
    /// Read from the file when the page is shown, not on every frame.
    keys: Hotkeys,
    last: Option<LastClip>,
    loading: Task<()>,
    _observe: Subscription,
}

impl RecordPage {
    pub fn new(
        recorder: Entity<Recorder>,
        config: std::path::PathBuf,
        texts: &'static Texts,
        cx: &mut Context<Self>,
    ) -> Self {
        let observe = cx.observe(&recorder, |this, _, cx| {
            this.follow_last_saved(cx);
            cx.notify();
        });
        let mut page = Self {
            recorder,
            config,
            texts,
            keys: Hotkeys::default(),
            last: None,
            loading: Task::ready(()),
            _observe: observe,
        };
        page.reload_keys();
        page
    }

    /// Picks up hotkeys changed on the settings page.
    pub fn reload_keys(&mut self) {
        self.keys = Settings::load_or_create(&self.config)
            .map(|s| s.hotkeys)
            .unwrap_or_default();
    }

    fn send(&self, request: Request, cx: &mut Context<Self>) {
        self.recorder.update(cx, |r, cx| r.send(request, cx));
    }

    fn button(&self, id: &'static str, request: Request, cx: &mut Context<Self>) -> Button {
        Button::new(id).on_click(cx.listener(move |this, _, _, cx| this.send(request, cx)))
    }

    /// The buffered time in large figures and the switch that keeps it.
    fn headline(&self, status: &Status, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        let window = status.window_seconds.max(1) as f64;
        let colour = if status.replay_on {
            cx.theme().foreground
        } else {
            cx.theme().muted_foreground
        };
        let time = h_flex()
            .items_baseline()
            .gap_2()
            .child(
                div()
                    .text_size(px(88.0))
                    .line_height(px(92.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colour)
                    .child(clock(status.buffered_seconds.min(window))),
            )
            .child(
                div()
                    .text_size(px(26.0))
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("/ {}", clock(window))),
            );
        let toggle =
            h_flex().gap_3().child(div().child(t.replay_title)).child(
                switch("replay", cx)
                    .checked(status.replay_on)
                    .accessibility_label(t.replay_title)
                    .on_click(cx.listener(|this, on: &bool, _, cx| {
                        this.send(Request::Replay { on: *on }, cx)
                    })),
            );
        h_flex()
            .justify_between()
            .items_end()
            .child(time)
            .child(toggle.pb_4())
    }

    /// Save buttons on the left, the length of the buffer on the right.
    fn saves(&self, status: &Status, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        let nothing = status.buffered_seconds <= 0.0;
        let mut saves = h_flex().gap_1().child(
            self.button("save", Request::Save { seconds: None }, cx)
                .primary()
                .large()
                .icon(IconName::Scissors)
                .label(t.save_clip)
                .child(shortcut(self.keys.save_clip.clone()))
                .disabled(nothing),
        );
        for (id, seconds) in [("save-15", 15), ("save-30", 30), ("save-60", 60)] {
            if seconds < status.window_seconds {
                let request = Request::Save {
                    seconds: Some(seconds),
                };
                saves = saves.child(
                    self.button(id, request, cx)
                        .ghost()
                        .large()
                        .label(format!("{} {}", t.last, length_label(seconds)))
                        .disabled(nothing),
                );
            }
        }
        let lengths = choice(
            "length",
            LENGTHS.map(|s| (s, length_label(s))),
            &status.window_seconds,
            |this: &mut Self, seconds, cx| this.send(Request::Length { seconds }, cx),
            cx,
        );
        h_flex()
            .justify_between()
            .flex_wrap()
            .gap_4()
            .child(saves)
            .child(lengths)
    }

    /// Recording into one file, as a single line between two rules.
    fn recording(&self, status: &Status, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        let key = shortcut(self.keys.toggle_recording.clone());
        let (state, button) = match status.recording_seconds {
            Some(seconds) => (
                h_flex()
                    .gap_3()
                    .child(div().size_2p5().rounded_full().bg(cx.theme().danger))
                    .child(t.recording_now)
                    .child(muted(clock(seconds), cx)),
                self.button("record", Request::Record { on: false }, cx)
                    .danger()
                    .icon(IconName::Square)
                    .label(t.record_stop)
                    .child(key),
            ),
            None => (
                h_flex()
                    .gap_3()
                    .child(div().size_2p5().rounded_full().bg(cx.theme().input))
                    .child(muted(t.record_idle, cx).text_base()),
                self.button("record", Request::Record { on: true }, cx)
                    .outline()
                    .icon(IconName::CircleDot)
                    .label(t.record_start)
                    .child(key),
            ),
        };
        h_flex()
            .py_5()
            .justify_between()
            .border_t_1()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(state)
            .child(button)
    }

    /// Something is wrong: said once, at the top, in red.
    fn problem(&self, problem: String, cx: &App) -> Div {
        h_flex()
            .gap_2p5()
            .px_4()
            .py_3()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().danger.opacity(0.35))
            .bg(cx.theme().danger.opacity(0.08))
            .text_sm()
            .text_color(cx.theme().danger)
            .child(Icon::new(IconName::CircleAlert).size_4().flex_none())
            .child(problem)
    }

    fn offline(&self, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        v_flex()
            .items_start()
            .gap_4()
            .py_8()
            .child(muted(t.offline, cx).text_base())
            .child(
                Button::new("start")
                    .primary()
                    .large()
                    .icon(IconName::Play)
                    .label(t.start_recorder)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.recorder.update(cx, |r, cx| r.start(cx));
                    })),
            )
    }

    fn buffer(&self, status: &Status, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        v_flex()
            .gap_5()
            .child(self.headline(status, cx))
            .child(timeline(status, t.now, cx))
            .when(status.limited_by_memory, |d| {
                d.child(
                    h_flex()
                        .gap_2()
                        .text_sm()
                        .text_color(cx.theme().warning)
                        .child(Icon::new(IconName::TriangleAlert).size_4().flex_none())
                        .child(t.memory_short),
                )
            })
            .child(self.saves(status, cx))
    }
}

impl Render for RecordPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.texts;
        let recorder = self.recorder.read(cx);
        let (status, error, connecting) = (
            recorder.status.clone(),
            recorder.error.clone(),
            recorder.connecting(),
        );
        let content = page().gap_10().child(page_header(t.nav_record, div()));
        let content = match status {
            None if connecting => content.child(muted(t.connecting, cx)),
            None => content.child(self.offline(cx)),
            Some(status) => {
                let problem = error.or_else(|| status.problem.clone());
                content
                    .when_some(problem, |content, problem| {
                        content.child(self.problem(problem, cx))
                    })
                    .child(self.buffer(&status, cx))
                    .child(self.recording(&status, cx))
                    .children(self.last_saved(cx))
            }
        };
        div().size_full().overflow_y_scrollbar().child(content)
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: GPUI has its own `test` macro.
    use super::length_label;

    #[test]
    fn names_lengths_in_their_largest_unit() {
        assert_eq!(length_label(30), "30 s");
        assert_eq!(length_label(600), "10 min");
        assert_eq!(length_label(3600), "1 h");
        assert_eq!(length_label(90), "90 s");
    }
}
