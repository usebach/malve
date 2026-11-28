//! The recording page: the replay buffer, manual recording and what the
//! recorder is doing right now.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme, Disableable, Icon, Sizable, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use malve_core::ipc::{Request, Status};
use malve_core::settings::Settings;

use crate::platform;
use crate::recorder::Recorder;
use crate::text::Texts;
use crate::theme;
use crate::widgets::{
    choice, clock, frame, key, megabytes, muted, page, page_header, panel, row, rows, stat,
};

pub const LENGTHS: [u64; 5] = [30, 60, 120, 300, 600];

pub fn length_label(seconds: u64) -> SharedString {
    match seconds {
        s if s < 60 => format!("{s} s").into(),
        s if s % 60 == 0 => format!("{} min", s / 60).into(),
        s => format!("{s} s").into(),
    }
}

pub struct RecordPage {
    recorder: Entity<Recorder>,
    config: std::path::PathBuf,
    texts: &'static Texts,
    _observe: Subscription,
}

impl RecordPage {
    pub fn new(
        recorder: Entity<Recorder>,
        config: std::path::PathBuf,
        texts: &'static Texts,
        cx: &mut Context<Self>,
    ) -> Self {
        let observe = cx.observe(&recorder, |_, _, cx| cx.notify());
        Self {
            recorder,
            config,
            texts,
            _observe: observe,
        }
    }

    fn send(&self, request: Request, cx: &mut Context<Self>) {
        self.recorder.update(cx, |r, cx| r.send(request, cx));
    }

    fn button(&self, id: &'static str, request: Request, cx: &mut Context<Self>) -> Button {
        Button::new(id).on_click(cx.listener(move |this, _, _, cx| this.send(request, cx)))
    }

    /// The buffered time in large figures, so it reads at a glance.
    fn buffered(&self, status: &Status, cx: &App) -> Div {
        let window = status.window_seconds.max(1) as f64;
        h_flex()
            .items_baseline()
            .gap_1p5()
            .child(
                div()
                    .text_size(px(34.0))
                    .line_height(px(40.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if status.replay_on {
                        cx.theme().foreground
                    } else {
                        cx.theme().muted_foreground
                    })
                    .child(clock(status.buffered_seconds.min(window))),
            )
            .child(muted(format!("/ {}", clock(window)), cx))
    }

    /// How full the buffer is.
    fn meter(&self, status: &Status, cx: &App) -> Div {
        let window = status.window_seconds.max(1) as f64;
        let share = (status.buffered_seconds / window).clamp(0.0, 1.0) as f32;
        div()
            .h(px(6.0))
            .w_full()
            .rounded_full()
            .bg(cx.theme().input)
            .overflow_hidden()
            .child(
                div()
                    .h_full()
                    .rounded_full()
                    .bg(if status.replay_on {
                        theme::live(cx)
                    } else {
                        cx.theme().muted_foreground
                    })
                    .w(relative(share)),
            )
    }

    fn replay(&self, status: &Status, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        let switch = Switch::new("replay")
            .checked(status.replay_on)
            .color(theme::live(cx))
            .accessibility_label(t.replay_title)
            .on_click(
                cx.listener(|this, on: &bool, _, cx| this.send(Request::Replay { on: *on }, cx)),
            );
        let lengths = choice(
            "length",
            LENGTHS.map(|s| (s, length_label(s))),
            &status.window_seconds,
            |this: &mut Self, seconds, cx| this.send(Request::Length { seconds }, cx),
            cx,
        );
        let nothing = status.buffered_seconds <= 0.0;
        let mut saves = h_flex().gap_1().child(
            self.button("save", Request::Save { seconds: None }, cx)
                .primary()
                .icon(IconName::Scissors)
                .label(t.save_clip)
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
                        .label(format!("{} {}", t.last, length_label(seconds)))
                        .disabled(nothing),
                );
            }
        }
        let body = v_flex()
            .gap_4()
            .p_5()
            .child(
                h_flex()
                    .justify_between()
                    .items_end()
                    .gap_4()
                    .flex_wrap()
                    .child(self.buffered(status, cx))
                    .child(lengths),
            )
            .child(self.meter(status, cx))
            .child(saves)
            .when(status.limited_by_memory, |body| {
                body.child(
                    h_flex()
                        .gap_2()
                        .text_sm()
                        .text_color(cx.theme().warning)
                        .child(Icon::new(IconName::TriangleAlert).size_4().flex_none())
                        .child(t.memory_short),
                )
            });
        frame(
            t.replay_title,
            Some(switch.into_any_element()),
            panel(cx).child(body),
            cx,
        )
    }

    fn recording(&self, status: &Status, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        let (state, button) = match status.recording_seconds {
            Some(seconds) => (
                h_flex()
                    .gap_2p5()
                    .child(div().size_2().rounded_full().bg(cx.theme().danger))
                    .child(div().text_sm().child(t.recording_now))
                    .child(muted(clock(seconds), cx)),
                self.button("record", Request::Record { on: false }, cx)
                    .danger()
                    .icon(IconName::Square)
                    .label(t.record_stop),
            ),
            None => (
                h_flex()
                    .gap_2p5()
                    .child(div().size_2().rounded_full().bg(cx.theme().input))
                    .child(muted(t.record_idle, cx)),
                self.button("record", Request::Record { on: true }, cx)
                    .outline()
                    .icon(IconName::CircleDot)
                    .label(t.record_start),
            ),
        };
        let line = h_flex()
            .min_h(px(56.0))
            .px_4()
            .justify_between()
            .child(state)
            .child(button);
        frame(t.record_title, None, panel(cx).child(line), cx)
    }

    /// The newest file, with buttons to watch it or find it.
    fn last_saved(&self, path: std::path::PathBuf, cx: &App) -> Div {
        let t = self.texts;
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let (play, show) = (path.clone(), path);
        let actions = h_flex()
            .gap_1()
            .child(
                Button::new("play-last")
                    .ghost()
                    .small()
                    .icon(IconName::Play)
                    .tooltip(t.play)
                    .on_click(move |_, _, _| {
                        let _ = platform::open(&play);
                    }),
            )
            .child(
                Button::new("show-last")
                    .ghost()
                    .small()
                    .icon(IconName::FolderOpen)
                    .tooltip(t.show_folder)
                    .on_click(move |_, _, _| {
                        let _ = platform::show_in_folder(&show);
                    }),
            );
        h_flex()
            .px_4()
            .py_2p5()
            .gap_4()
            .justify_between()
            .child(
                v_flex()
                    .min_w_0()
                    .gap_0p5()
                    .child(muted(t.last_saved, cx).text_xs())
                    .child(div().text_sm().child(name)),
            )
            .child(actions)
    }

    fn details(&self, status: &Status, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        let figures = h_flex()
            .p_4()
            .gap_10()
            .flex_wrap()
            .child(stat(t.memory, megabytes(status.memory_bytes), cx))
            .child(stat(t.footage, megabytes(status.footage_bytes), cx))
            .child(stat(t.dropped, status.dropped_frames.to_string(), cx));
        let mut items = vec![figures.into_any_element()];
        if let Some(path) = status.last_saved.clone() {
            items.push(self.last_saved(path, cx).into_any_element());
        }
        let video = status
            .video
            .clone()
            .map(|v| muted(v, cx).text_xs().into_any_element());
        frame(t.video_title, video, rows(items, cx), cx)
    }

    fn hotkeys(&self, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        let keys = Settings::load_or_create(&self.config)
            .map(|s| s.hotkeys)
            .unwrap_or_default();
        let items = [
            (t.hotkey_save, keys.save_clip),
            (t.hotkey_record, keys.toggle_recording),
            (t.hotkey_menu, keys.open_menu),
        ]
        .map(|(label, combo)| {
            row(label, key(combo, cx))
                .min_h(px(44.0))
                .into_any_element()
        });
        frame(t.hotkeys_title, None, rows(items, cx), cx)
    }

    /// A problem the recorder reported, as a quiet red banner.
    fn problem(&self, problem: String, cx: &App) -> Div {
        h_flex()
            .gap_2()
            .px_3()
            .py_2()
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
        let start = Button::new("start")
            .primary()
            .icon(IconName::Play)
            .label(t.start_recorder)
            .on_click(cx.listener(|this, _, _, cx| {
                this.recorder.update(cx, |r, cx| r.start(cx));
            }));
        let line = h_flex()
            .min_h(px(56.0))
            .px_4()
            .justify_between()
            .child(muted(t.offline, cx))
            .child(start);
        frame(t.record_title, None, panel(cx).child(line), cx)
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
        let content = page().child(page_header(t.nav_record, div()));
        let content = match status {
            None if connecting => content.child(muted(t.connecting, cx)),
            None => content.child(self.offline(cx)),
            Some(status) => {
                let problem = error.or_else(|| status.problem.clone());
                content
                    .when_some(problem, |content, problem| {
                        content.child(self.problem(problem, cx))
                    })
                    .child(self.replay(&status, cx))
                    .child(self.recording(&status, cx))
                    .child(self.details(&status, cx))
                    .child(self.hotkeys(cx))
            }
        };
        div().size_full().overflow_y_scrollbar().child(content)
    }
}
