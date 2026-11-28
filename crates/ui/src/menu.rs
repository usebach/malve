//! The menu that opens over a game: record, clip, change the length, and be
//! gone again. Number keys work, because games often hide the pointer.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme, Disableable, Sizable, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use malve_core::ipc::{Request, Status};

use crate::platform;
use crate::record::{LENGTHS, length_label};
use crate::recorder::Recorder;
use crate::text::Texts;
use crate::widgets::{choice, clock, muted};

pub const WIDTH: f32 = 340.0;
pub const HEIGHT: f32 = 430.0;
/// While the window appears, Windows may move the focus back and forth.
const SETTLE: Duration = Duration::from_secs(1);

pub struct Menu {
    recorder: Entity<Recorder>,
    config: PathBuf,
    texts: &'static Texts,
    focus: FocusHandle,
    active_since: Option<Instant>,
    _observe: [Subscription; 2],
}

impl Menu {
    pub fn new(
        recorder: Entity<Recorder>,
        config: PathBuf,
        texts: &'static Texts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let observe = [
            cx.observe(&recorder, |_, _, cx| cx.notify()),
            // Clicking back into the game closes the menu, once it has been
            // usable for a moment.
            cx.observe_window_activation(window, |this: &mut Self, window, cx| {
                if window.is_window_active() {
                    this.active_since.get_or_insert_with(Instant::now);
                } else if this.active_since.is_some_and(|t| t.elapsed() >= SETTLE) {
                    cx.quit();
                } else {
                    this.active_since = None;
                }
            }),
        ];
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self {
            recorder,
            config,
            texts,
            focus,
            active_since: None,
            _observe: observe,
        }
    }

    fn send(&self, request: Request, cx: &mut Context<Self>) {
        self.recorder.update(cx, |r, cx| r.send(request, cx));
    }

    /// Saves and closes, so playing goes on at once.
    fn clip(&self, seconds: Option<u64>, cx: &mut Context<Self>) {
        cx.spawn(async move |_, cx| {
            let _ = cx
                .background_spawn(async move { platform::send(Request::Save { seconds }) })
                .await;
            cx.update(|cx| cx.quit());
        })
        .detach();
    }

    fn toggle_recording(&self, cx: &mut Context<Self>) {
        let status = self.recorder.read(cx).status.as_ref();
        let on = status.is_some_and(|s| s.recording_seconds.is_none());
        if status.is_some() {
            self.send(Request::Record { on }, cx);
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "escape" => cx.quit(),
            "1" => self.clip(None, cx),
            "2" => self.clip(Some(15), cx),
            "3" => self.clip(Some(30), cx),
            "r" => self.toggle_recording(cx),
            _ => {}
        }
    }

    /// Opens the main window as its own program and closes the menu.
    fn open_window(&self, page: &'static str, cx: &mut Context<Self>) {
        if let Ok(program) = std::env::current_exe() {
            let _ = std::process::Command::new(program)
                .arg("--config")
                .arg(&self.config)
                .args(["--page", page])
                .spawn();
        }
        cx.quit();
    }

    fn controls(&self, status: &Status, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        let record = match status.recording_seconds {
            Some(seconds) => Button::new("record")
                .danger()
                .icon(IconName::Square)
                .label(format!("{} · {}", t.record_stop, clock(seconds))),
            None => Button::new("record")
                .outline()
                .icon(IconName::CircleDot)
                .label(t.record_start),
        }
        .w_full()
        .on_click(cx.listener(|this, _, _, cx| this.toggle_recording(cx)));

        let nothing = status.buffered_seconds <= 0.0;
        let clip = Button::new("clip")
            .primary()
            .icon(IconName::Scissors)
            .label(format!(
                "{} ({})",
                t.save_clip,
                clock(status.buffered_seconds.min(status.window_seconds as f64))
            ))
            .w_full()
            .disabled(nothing)
            .on_click(cx.listener(|this, _, _, cx| this.clip(None, cx)));
        let part = |id: &'static str, seconds: u64, cx: &mut Context<Self>| {
            Button::new(id)
                .outline()
                .small()
                .label(format!("{} {}", t.last, length_label(seconds)))
                .disabled(nothing)
                .on_click(cx.listener(move |this, _, _, cx| this.clip(Some(seconds), cx)))
        };
        let parts = h_flex()
            .gap_2()
            .child(part("clip-15", 15, cx))
            .child(part("clip-30", 30, cx))
            .child(part("clip-60", 60, cx));
        let lengths = choice(
            "menu-length",
            LENGTHS.map(|s| (s, length_label(s))),
            &status.window_seconds,
            |this: &mut Self, seconds, cx| this.send(Request::Length { seconds }, cx),
            cx,
        );
        let replay = Switch::new("menu-replay")
            .checked(status.replay_on)
            .label(t.replay_title)
            .on_click(
                cx.listener(|this, on: &bool, _, cx| this.send(Request::Replay { on: *on }, cx)),
            );
        v_flex()
            .gap_3()
            .child(clip)
            .child(parts)
            .child(record)
            .child(muted(t.length_title, cx))
            .child(lengths)
            .child(replay)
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
            None if connecting => muted(t.connecting, cx),
            None => muted(t.offline, cx),
        };
        let open = |id: &'static str, label: &'static str, page, cx: &mut Context<Self>| {
            Button::new(id)
                .ghost()
                .small()
                .label(label)
                .on_click(cx.listener(move |this, _, _, cx| this.open_window(page, cx)))
        };
        v_flex()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .size_full()
            .gap_3()
            .p_4()
            .bg(cx.theme().popover)
            .text_color(cx.theme().foreground)
            .border_1()
            .border_color(cx.theme().primary)
            .child(
                h_flex()
                    .justify_between()
                    .child(div().font_weight(FontWeight::BOLD).child("Malve"))
                    .child(
                        Button::new("close-menu")
                            .ghost()
                            .small()
                            .icon(IconName::X)
                            .accessibility_label(t.close)
                            .on_click(|_, _, cx| cx.quit()),
                    ),
            )
            .children(error.map(|e| div().text_sm().text_color(cx.theme().danger).child(e)))
            .child(body)
            .child(div().flex_1())
            .child(
                h_flex()
                    .gap_1()
                    .child(open("open-library", t.nav_library, "library", cx))
                    .child(open("open-settings", t.nav_settings, "settings", cx)),
            )
            .child(muted(t.menu_hint, cx).text_xs())
    }
}
