//! The recording page: the replay buffer, manual recording and what the
//! recorder is doing right now.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme, Disableable, Sizable, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use malve_core::ipc::{Request, Status};
use malve_core::settings::Settings;

use crate::platform;
use crate::recorder::Recorder;
use crate::text::Texts;
use crate::widgets::{card, choice, clock, key, megabytes, muted};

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

    fn replay(&self, status: &Status, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        let on = status.replay_on;
        let window = status.window_seconds.max(1) as f64;
        let share = (status.buffered_seconds / window).clamp(0.0, 1.0) as f32;
        let switch = Switch::new("replay").checked(on).on_click(
            cx.listener(|this, on: &bool, _, cx| this.send(Request::Replay { on: *on }, cx)),
        );
        let state = if on { t.replay_on } else { t.replay_off };
        let bar = div().h_2().rounded_full().bg(cx.theme().secondary).child(
            div()
                .h_2()
                .rounded_full()
                .bg(cx.theme().primary)
                .w(relative(share)),
        );
        let nothing = status.buffered_seconds <= 0.0;
        let mut saves = h_flex().flex_wrap().gap_2().child(
            self.button("save", Request::Save { seconds: None }, cx)
                .primary()
                .icon(IconName::Save)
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
                        .outline()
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
        card(t.replay_title, cx)
            .child(h_flex().gap_3().child(switch).child(muted(state, cx)))
            .child(bar)
            .child(muted(
                format!(
                    "{}: {} / {}",
                    t.buffered,
                    clock(status.buffered_seconds.min(window)),
                    clock(window)
                ),
                cx,
            ))
            .child(saves)
            .child(muted(t.length_title, cx))
            .child(lengths)
            .when(status.limited_by_memory, |card| {
                card.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().warning)
                        .child(t.memory_short),
                )
            })
    }

    fn recording(&self, status: &Status, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        let button = match status.recording_seconds {
            Some(_) => self
                .button("record", Request::Record { on: false }, cx)
                .danger()
                .icon(IconName::Square)
                .label(t.record_stop),
            None => self
                .button("record", Request::Record { on: true }, cx)
                .primary()
                .icon(IconName::CircleDot)
                .label(t.record_start),
        };
        let state = match status.recording_seconds {
            Some(seconds) => div().text_color(cx.theme().danger).child(format!(
                "● {} {}",
                t.recording_now,
                clock(seconds)
            )),
            None => muted(t.record_hint, cx),
        };
        card(t.record_title, cx)
            .child(state)
            .child(h_flex().child(button))
    }

    fn details(&self, status: &Status, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        let stat = |label: &'static str, value: String, cx: &App| {
            v_flex().child(muted(label, cx)).child(value)
        };
        let video = status.video.clone().unwrap_or_else(|| "–".into());
        let mut block = card(t.video_title, cx).child(video).child(
            h_flex()
                .gap_8()
                .child(stat(t.memory, megabytes(status.memory_bytes), cx))
                .child(stat(t.footage, megabytes(status.footage_bytes), cx))
                .child(stat(t.dropped, status.dropped_frames.to_string(), cx)),
        );
        if let Some(path) = status.last_saved.clone() {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let (play, show) = (path.clone(), path.clone());
            block = block
                .child(muted(format!("{}: {name}", t.last_saved), cx))
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            Button::new("play-last")
                                .small()
                                .outline()
                                .icon(IconName::Play)
                                .label(t.play)
                                .on_click(move |_, _, _| {
                                    let _ = platform::open(&play);
                                }),
                        )
                        .child(
                            Button::new("show-last")
                                .small()
                                .outline()
                                .icon(IconName::FolderOpen)
                                .label(t.show_folder)
                                .on_click(move |_, _, _| {
                                    let _ = platform::show_in_folder(&show);
                                }),
                        ),
                );
        }
        block
    }

    fn hotkeys(&self, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        let keys = Settings::load_or_create(&self.config)
            .map(|s| s.hotkeys)
            .unwrap_or_default();
        let row = |label: &'static str, combo: String, cx: &App| {
            h_flex()
                .justify_between()
                .child(muted(label, cx))
                .child(key(combo, cx))
        };
        card(t.hotkeys_title, cx)
            .child(row(t.hotkey_save, keys.save_clip, cx))
            .child(row(t.hotkey_record, keys.toggle_recording, cx))
            .child(row(t.hotkey_menu, keys.open_menu, cx))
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
        let content = v_flex().gap_4().p_6().max_w(px(720.0));
        let content = match status {
            None if connecting => content.child(muted(t.connecting, cx)),
            None => content.child(muted(t.offline, cx)).child(
                h_flex().child(
                    Button::new("start")
                        .primary()
                        .label(t.start_recorder)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.recorder.update(cx, |r, cx| r.start(cx));
                        })),
                ),
            ),
            Some(status) => {
                let problem = error.or_else(|| status.problem.clone());
                content
                    .when_some(problem, |content, problem| {
                        content.child(div().text_color(cx.theme().danger).child(problem))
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
