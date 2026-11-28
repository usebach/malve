//! The cards of the settings page.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Sizable, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use malve_core::media::Codec;
use malve_core::settings::{Language, Quality, StorageKind};

use super::SettingsPage;
use super::form::SourceKind;
use crate::widgets::{choice, frame, row, rows};

/// Typed values share one width, so the rows line up.
const INPUT_WIDTH: f32 = 260.0;

fn input(state: &Entity<InputState>) -> Div {
    div().w(px(INPUT_WIDTH)).child(Input::new(state).small())
}

/// A frame of rows.
fn section(title: &'static str, items: Vec<AnyElement>, cx: &App) -> Div {
    frame(title, None, rows(items, cx), cx)
}

impl SettingsPage {
    /// A row of buttons that changes the draft.
    fn pick<T: Clone + PartialEq + 'static>(
        &self,
        id: &'static str,
        options: Vec<(T, SharedString)>,
        selected: &T,
        set: impl Fn(&mut Self, T) + Clone + 'static,
        cx: &mut Context<Self>,
    ) -> Div {
        choice(
            id,
            options,
            selected,
            move |page: &mut Self, value, cx| {
                set(page, value);
                page.touched(cx);
            },
            cx,
        )
    }

    pub(super) fn capture_section(&self, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        let mut sources = vec![(SourceKind::Primary, t.source_primary.into())];
        if self.displays.len() > 1 {
            for (number, size) in (1..).zip(&self.displays) {
                let label = format!("{} {number} ({size})", t.source_display);
                sources.push((SourceKind::Display(number), label.into()));
            }
        }
        sources.push((SourceKind::Window, t.source_window.into()));
        let source = self.pick(
            "source",
            sources,
            &self.source,
            |page, value| page.source = value,
            cx,
        );
        let fps = self.pick(
            "fps",
            [30, 60, 120, 144]
                .map(|f| (f, format!("{f} fps").into()))
                .to_vec(),
            &self.draft.capture.fps,
            |page, value| page.draft.capture.fps = value,
            cx,
        );
        let resolution = self.pick(
            "resolution",
            ["native", "2160p", "1440p", "1080p", "720p"]
                .map(|r| {
                    let label = if r == "native" { t.native } else { r };
                    (r.to_string(), label.into())
                })
                .to_vec(),
            &self.draft.capture.resolution,
            |page, value| page.draft.capture.resolution = value,
            cx,
        );
        let cursor = Switch::new("cursor")
            .checked(self.draft.capture.cursor)
            .accessibility_label(t.cursor)
            .on_click(cx.listener(|page, on: &bool, _, cx| {
                page.draft.capture.cursor = *on;
                page.touched(cx);
            }));
        let mut items = vec![row(t.source, source).into_any_element()];
        if self.source == SourceKind::Window {
            items.push(row(t.window_title, input(&self.fields.window_title)).into_any_element());
        }
        items.extend([
            row(t.fps, fps).into_any_element(),
            row(t.resolution, resolution).into_any_element(),
            row(t.cursor, cursor).into_any_element(),
        ]);
        section(t.capture_title, items, cx)
    }

    pub(super) fn video_section(&self, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        let codec = self.pick(
            "codec",
            vec![(Codec::H264, "H.264".into()), (Codec::Hevc, "HEVC".into())],
            &self.draft.video.codec,
            |page, value| page.draft.video.codec = value,
            cx,
        );
        let quality = self.pick(
            "quality",
            vec![
                (Quality::Low, t.quality_low.into()),
                (Quality::Medium, t.quality_medium.into()),
                (Quality::High, t.quality_high.into()),
                (Quality::Ultra, t.quality_ultra.into()),
            ],
            &self.draft.video.quality,
            |page, value| page.draft.video.quality = value,
            cx,
        );
        let items = vec![
            row(t.codec, codec).into_any_element(),
            row(t.quality, quality).into_any_element(),
            row(t.bitrate, input(&self.fields.bitrate)).into_any_element(),
        ];
        section(t.video_title, items, cx)
    }

    pub(super) fn buffer_section(&self, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        let storage = self.pick(
            "storage",
            vec![
                (StorageKind::Memory, t.storage_memory.into()),
                (StorageKind::Disk, t.storage_disk.into()),
            ],
            &self.draft.replay.storage,
            |page, value| page.draft.replay.storage = value,
            cx,
        );
        let mut items = vec![
            row(t.seconds, input(&self.fields.seconds)).into_any_element(),
            row(t.storage, storage).into_any_element(),
            row(t.memory_limit, input(&self.fields.memory_limit)).into_any_element(),
        ];
        if self.draft.replay.storage == StorageKind::Disk {
            items.push(row(t.disk_folder, input(&self.fields.disk_folder)).into_any_element());
        }
        section(t.buffer_title, items, cx)
    }

    pub(super) fn output_section(&self, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        let folder = h_flex()
            .gap_2()
            .child(
                div()
                    .w(px(INPUT_WIDTH - 40.0))
                    .child(Input::new(&self.fields.output_folder).small()),
            )
            .child(
                Button::new("browse")
                    .outline()
                    .small()
                    .icon(IconName::FolderOpen)
                    .tooltip(t.browse)
                    .on_click(cx.listener(|page, _, window, cx| page.browse(window, cx))),
            );
        let items = vec![
            row(t.output_folder, folder).into_any_element(),
            row(t.file_name, input(&self.fields.file_name)).into_any_element(),
        ];
        section(t.output_title, items, cx)
    }

    pub(super) fn hotkey_section(&self, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        let items = vec![
            row(t.hotkey_save, input(&self.fields.hotkey_save)).into_any_element(),
            row(t.hotkey_record, input(&self.fields.hotkey_record)).into_any_element(),
            row(t.hotkey_menu, input(&self.fields.hotkey_menu)).into_any_element(),
        ];
        section(t.hotkeys_title, items, cx)
    }

    pub(super) fn general_section(&self, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        let language = self.pick(
            "language",
            vec![
                (Language::Auto, t.language_auto.into()),
                (Language::De, "Deutsch".into()),
                (Language::En, "English".into()),
            ],
            &self.draft.app.language,
            |page, value| page.draft.app.language = value,
            cx,
        );
        section(
            t.general_title,
            vec![row(t.language, language).into_any_element()],
            cx,
        )
    }
}
