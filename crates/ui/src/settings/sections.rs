//! The cards of the settings page.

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
use crate::widgets::{card, choice, field};

fn input(state: &Entity<InputState>) -> Input {
    Input::new(state).small()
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
            .label(t.cursor)
            .on_click(cx.listener(|page, on: &bool, _, cx| {
                page.draft.capture.cursor = *on;
                page.touched(cx);
            }));
        card(t.capture_title, cx)
            .child(field(t.source, source, cx))
            .when(self.source == SourceKind::Window, |card| {
                card.child(field(t.window_title, input(&self.fields.window_title), cx))
            })
            .child(field(t.fps, fps, cx))
            .child(field(t.resolution, resolution, cx))
            .child(cursor)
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
        card(t.video_title, cx)
            .child(field(t.codec, codec, cx))
            .child(field(t.quality, quality, cx))
            .child(field(t.bitrate, input(&self.fields.bitrate), cx))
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
        card(t.buffer_title, cx)
            .child(field(t.seconds, input(&self.fields.seconds), cx))
            .child(field(t.storage, storage, cx))
            .child(field(t.memory_limit, input(&self.fields.memory_limit), cx))
            .when(self.draft.replay.storage == StorageKind::Disk, |card| {
                card.child(field(t.disk_folder, input(&self.fields.disk_folder), cx))
            })
    }

    pub(super) fn output_section(&self, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        let folder = h_flex()
            .gap_2()
            .child(div().flex_1().child(input(&self.fields.output_folder)))
            .child(
                Button::new("browse")
                    .outline()
                    .small()
                    .label(t.browse)
                    .on_click(cx.listener(|page, _, window, cx| page.browse(window, cx))),
            );
        card(t.output_title, cx)
            .child(field(t.output_folder, folder, cx))
            .child(field(t.file_name, input(&self.fields.file_name), cx))
    }

    pub(super) fn hotkey_section(&self, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        card(t.hotkeys_title, cx)
            .child(field(t.hotkey_save, input(&self.fields.hotkey_save), cx))
            .child(field(
                t.hotkey_record,
                input(&self.fields.hotkey_record),
                cx,
            ))
            .child(field(t.hotkey_menu, input(&self.fields.hotkey_menu), cx))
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
        card(t.general_title, cx).child(field(t.language, language, cx))
    }
}
