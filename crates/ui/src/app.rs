//! The main window: navigation on the left, one page on the right.

use std::path::PathBuf;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{ActiveTheme, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::library::LibraryPage;
use crate::record::RecordPage;
use crate::recorder::Recorder;
use crate::settings::SettingsPage;
use crate::text::Texts;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Record,
    Library,
    Settings,
}

pub struct MainView {
    page: Page,
    texts: &'static Texts,
    config: PathBuf,
    recorder: Entity<Recorder>,
    record: Entity<RecordPage>,
    /// Built when first shown. Settings are rebuilt on every visit so they
    /// show what is in the file.
    library: Option<Entity<LibraryPage>>,
    settings: Option<Entity<SettingsPage>>,
}

impl MainView {
    pub fn new(
        page: Page,
        recorder: Entity<Recorder>,
        config: PathBuf,
        texts: &'static Texts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let record = cx.new(|cx| RecordPage::new(recorder.clone(), config.clone(), texts, cx));
        let mut view = Self {
            page,
            texts,
            config,
            recorder,
            record,
            library: None,
            settings: None,
        };
        view.show(page, window, cx);
        view
    }

    fn show(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        let (recorder, config, texts) = (self.recorder.clone(), self.config.clone(), self.texts);
        match page {
            Page::Record => {}
            Page::Library => match &self.library {
                Some(library) => library.update(cx, |library, cx| library.refresh(cx)),
                None => {
                    self.library = Some(cx.new(|cx| LibraryPage::new(recorder, config, texts, cx)));
                }
            },
            // Unsaved changes survive staying on the page.
            Page::Settings if self.page == Page::Settings && self.settings.is_some() => {}
            Page::Settings => {
                self.settings =
                    Some(cx.new(|cx| SettingsPage::new(recorder, config, texts, window, cx)));
            }
        }
        self.page = page;
        cx.notify();
    }

    fn nav(
        &self,
        page: Page,
        icon: IconName,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> Button {
        let active = self.page == page;
        Button::new(label)
            .icon(icon)
            .label(label)
            .w_full()
            .justify_start()
            .map(|b| if active { b.secondary() } else { b.ghost() })
            .on_click(cx.listener(move |this, _, window, cx| this.show(page, window, cx)))
    }
}

impl Render for MainView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.texts;
        let recording = self
            .recorder
            .read(cx)
            .status
            .as_ref()
            .and_then(|s| s.recording_seconds)
            .is_some();
        let sidebar = v_flex()
            .w(px(190.0))
            .h_full()
            .flex_none()
            .gap_1()
            .p_3()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .gap_2()
                    .px_2()
                    .pb_3()
                    .child(div().size_3().rounded_full().bg(if recording {
                        cx.theme().danger
                    } else {
                        cx.theme().primary
                    }))
                    .child(div().font_weight(FontWeight::BOLD).child("Malve")),
            )
            .child(self.nav(Page::Record, IconName::CircleDot, t.nav_record, cx))
            .child(self.nav(Page::Library, IconName::Film, t.nav_library, cx))
            .child(self.nav(Page::Settings, IconName::Settings, t.nav_settings, cx));
        let content = match self.page {
            Page::Record => self.record.clone().into_any_element(),
            Page::Library => self
                .library
                .clone()
                .map_or_else(|| div().into_any_element(), |v| v.into_any_element()),
            Page::Settings => self
                .settings
                .clone()
                .map_or_else(|| div().into_any_element(), |v| v.into_any_element()),
        };
        h_flex()
            .size_full()
            .items_start()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(sidebar)
            .child(div().flex_1().min_w_0().h_full().child(content))
    }
}
