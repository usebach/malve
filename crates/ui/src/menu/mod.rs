//! The menu that opens over a game: record, clip, change the length, and be
//! gone again. Number keys work, because games often hide the pointer.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui_kit::*;
use malve_core::ipc::Request;

use crate::platform;
use crate::recorder::Recorder;
use crate::text::Texts;

mod view;

pub const WIDTH: f32 = 380.0;
pub const HEIGHT: f32 = 376.0;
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
}
