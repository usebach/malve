//! The main window: its own title bar, navigation on the left with what the
//! recorder is doing, and one page on the right.

use std::path::PathBuf;

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme, Icon, TitleBar, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::library::LibraryPage;
use crate::record::RecordPage;
use crate::recorder::Recorder;
use crate::settings::SettingsPage;
use crate::text::Texts;
use crate::theme;
use crate::widgets::clock;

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
    ) -> Stateful<Div> {
        let active = self.page == page;
        let (text, quiet) = (cx.theme().foreground, cx.theme().muted_foreground);
        let (raised, hover, border) = (
            cx.theme().sidebar_accent,
            cx.theme().secondary_hover,
            cx.theme().border,
        );
        h_flex()
            .id(label)
            .h(px(32.0))
            .px_2p5()
            .gap_2p5()
            .rounded(px(7.0))
            .border_1()
            .text_sm()
            .cursor_pointer()
            .map(|d| {
                if active {
                    d.bg(raised).border_color(border).text_color(text)
                } else {
                    d.border_color(transparent_black())
                        .text_color(quiet)
                        .hover(|d| d.bg(hover.opacity(0.5)).text_color(text))
                }
            })
            .child(Icon::new(icon).size_4())
            .child(label)
            .on_click(cx.listener(move |this, _, window, cx| this.show(page, window, cx)))
    }

    /// What the recorder is doing, always in view at the foot of the sidebar.
    fn status(&self, cx: &App) -> Div {
        let t = self.texts;
        let status = self.recorder.read(cx).status.as_ref();
        let (dot, label, value) = match status {
            Some(s) if s.recording_seconds.is_some() => (
                cx.theme().danger,
                t.recording_now,
                clock(s.recording_seconds.unwrap_or_default()),
            ),
            Some(s) if s.replay_on => (
                theme::live(cx),
                t.replay_title,
                clock(s.buffered_seconds.min(s.window_seconds as f64)),
            ),
            Some(_) => (cx.theme().muted_foreground, t.replay_title, t.off.into()),
            None => (cx.theme().muted_foreground, t.offline_short, String::new()),
        };
        h_flex()
            .h(px(36.0))
            .px_2p5()
            .gap_2p5()
            .rounded(px(8.0))
            .border_1()
            .border_color(cx.theme().border)
            .text_xs()
            .child(div().size_1p5().flex_none().rounded_full().bg(dot))
            .child(div().flex_1().min_w_0().child(label))
            .child(div().text_color(cx.theme().muted_foreground).child(value))
    }
}

impl Render for MainView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.texts;
        let title_bar = TitleBar::new().child(
            h_flex()
                .gap_2()
                .child(div().size(px(14.0)).rounded(px(4.0)).bg(theme::live(cx)))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Malve"),
                ),
        );
        let sidebar = v_flex()
            .w(px(200.0))
            .h_full()
            .flex_none()
            .gap_0p5()
            .px_2()
            .pt_1()
            .pb_2()
            .child(self.nav(Page::Record, IconName::CircleDot, t.nav_record, cx))
            .child(self.nav(Page::Library, IconName::Film, t.nav_library, cx))
            .child(self.nav(Page::Settings, IconName::Settings, t.nav_settings, cx))
            .child(div().flex_1())
            .child(self.status(cx));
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
        // The page sits in a pane of its own, a step above the window.
        let pane = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .mr_2()
            .mb_2()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(theme::inset(cx))
            .overflow_hidden()
            .child(content);
        v_flex()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .font_family(cx.theme().font_family.clone())
            .child(title_bar)
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_start()
                    .child(sidebar)
                    .child(pane),
            )
    }
}
