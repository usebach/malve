//! The settings page. Everything in the config file can be changed here.

mod form;
mod sections;

use std::path::PathBuf;

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{ActiveTheme, Disableable, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use malve_core::ipc::Request;
use malve_core::settings::Settings;

use form::{Fields, SourceKind, source_of};

use crate::platform;
use crate::recorder::Recorder;
use crate::text::Texts;
use crate::widgets::muted;

pub struct SettingsPage {
    texts: &'static Texts,
    config: PathBuf,
    recorder: Entity<Recorder>,
    /// What the buttons and switches currently say.
    draft: Settings,
    source: SourceKind,
    fields: Fields,
    displays: Vec<String>,
    dirty: bool,
    /// The outcome of the last save; `true` for a problem.
    message: Option<(String, bool)>,
}

/// Reads the file, falling back to the defaults and saying why.
fn load(config: &std::path::Path) -> (Settings, Option<(String, bool)>) {
    match Settings::load_or_create(config) {
        Ok(settings) => (settings, None),
        Err(reason) => (Settings::default(), Some((reason, true))),
    }
}

impl SettingsPage {
    pub fn new(
        recorder: Entity<Recorder>,
        config: PathBuf,
        texts: &'static Texts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (draft, message) = load(&config);
        Self {
            texts,
            source: source_of(&draft).0,
            fields: Fields::new(&draft, window, cx),
            displays: platform::displays(),
            draft,
            config,
            recorder,
            dirty: false,
            message,
        }
    }

    fn touched(&mut self, cx: &mut Context<Self>) {
        self.dirty = true;
        self.message = None;
        cx.notify();
    }

    fn discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (draft, message) = load(&self.config);
        self.source = source_of(&draft).0;
        self.fields = Fields::new(&draft, window, cx);
        self.draft = draft;
        self.message = message;
        self.dirty = false;
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let result = self
            .fields
            .apply(&self.draft, self.source, self.texts.not_a_number, cx)
            .and_then(|settings| {
                settings.save(&self.config)?;
                Ok(settings)
            });
        match result {
            Ok(settings) => {
                self.draft = settings;
                self.dirty = false;
                self.message = Some((self.texts.saved.to_string(), false));
                // Problems applying them show on the recording page too.
                self.recorder
                    .update(cx, |r, cx| r.send(Request::Reload, cx));
            }
            Err(reason) => self.message = Some((reason, true)),
        }
        cx.notify();
    }

    fn browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        });
        let field = self.fields.output_folder.clone();
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else {
                return;
            };
            let Some(path) = paths.first() else {
                return;
            };
            let text = path.display().to_string();
            let _ = this.update_in(cx, |this, window, cx| {
                field.update(cx, |field, cx| field.set_value(text, window, cx));
                this.touched(cx);
            });
        })
        .detach();
    }
}

impl Render for SettingsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.texts;
        let footer = h_flex()
            .gap_3()
            .px_6()
            .py_3()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                Button::new("save-settings")
                    .primary()
                    .label(t.save)
                    .disabled(!self.dirty)
                    .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
            )
            .child(
                Button::new("discard")
                    .ghost()
                    .label(t.discard)
                    .disabled(!self.dirty)
                    .on_click(cx.listener(|this, _, window, cx| this.discard(window, cx))),
            )
            .child(match &self.message {
                Some((message, true)) => div()
                    .flex_1()
                    .min_w_0()
                    .text_sm()
                    .text_color(cx.theme().danger)
                    .child(message.clone()),
                Some((message, false)) => muted(message.clone(), cx),
                None if self.dirty => muted(t.unsaved, cx),
                None => div(),
            });
        let sections = v_flex()
            .gap_4()
            .p_6()
            .max_w(px(720.0))
            .child(self.capture_section(cx))
            .child(self.video_section(cx))
            .child(self.buffer_section(cx))
            .child(self.output_section(cx))
            .child(self.hotkey_section(cx))
            .child(self.general_section(cx));
        v_flex()
            .size_full()
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(div().size_full().overflow_y_scrollbar().child(sections)),
            )
            .child(footer)
    }
}
