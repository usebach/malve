//! The newest saved clip on the record page, with its preview picture, so a
//! save can be checked at a glance.

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{ActiveTheme, Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::RecordPage;
use malve_core::settings::Settings;

use crate::library::clips;
use crate::platform;
use crate::widgets::muted;

const PICTURE: (f32, f32) = (176.0, 99.0);

/// The clip shown and its picture, once loaded.
pub struct LastClip {
    pub path: PathBuf,
    pub picture: Option<Arc<RenderImage>>,
}

impl RecordPage {
    /// Loads the picture of a newly saved clip in the background and lets
    /// the previous one leave the GPU's atlas.
    pub(super) fn follow_last_saved(&mut self, cx: &mut Context<Self>) {
        let newest = self
            .recorder
            .read(cx)
            .status
            .as_ref()
            .and_then(|s| s.last_saved.clone());
        // Until the recorder saves something, the clip found on disk stays.
        if let Some(path) = newest
            && Some(&path) != self.last.as_ref().map(|l| &l.path)
        {
            self.show_clip(path, cx);
        }
    }

    /// Looks for the newest clip in the clip folder, so the page shows one
    /// right after a restart too.
    pub(super) fn find_newest(&mut self, cx: &mut Context<Self>) {
        let Ok(folder) = Settings::load_or_create(&self.config).and_then(|s| s.output_folder())
        else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_spawn(async move { clips::newest(&folder) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(path) = found
                    && this.last.is_none()
                {
                    this.show_clip(path, cx);
                }
            });
        })
        .detach();
    }

    fn show_clip(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if let Some(LastClip {
            picture: Some(old), ..
        }) = self.last.take()
        {
            cx.drop_image(old, None);
        }
        self.last = Some(LastClip {
            path: path.clone(),
            picture: None,
        });
        // Replacing the task drops an older load still running.
        self.loading = cx.spawn(async move |this, cx| {
            let file = path.clone();
            let picture = cx
                .background_spawn(async move { clips::preview(&file) })
                .await;
            let _ = this.update(cx, |this, cx| match &mut this.last {
                Some(last) if last.path == path => {
                    last.picture = picture;
                    cx.notify();
                }
                // A newer clip arrived meanwhile.
                _ => {
                    if let Some(picture) = picture {
                        cx.drop_image(picture, None);
                    }
                }
            });
        });
    }

    pub(super) fn last_saved(&self, cx: &App) -> Option<Div> {
        let t = self.texts;
        let last = self.last.as_ref()?;
        let name = last
            .path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let (play, show) = (last.path.clone(), last.path.clone());
        let picture = div()
            .w(px(PICTURE.0))
            .h(px(PICTURE.1))
            .flex_none()
            .rounded(px(8.0))
            .overflow_hidden()
            .bg(cx.theme().secondary)
            .flex()
            .items_center()
            .justify_center()
            .child(match last.picture.clone() {
                Some(image) => img(image)
                    .size_full()
                    .rounded(px(8.0))
                    .object_fit(ObjectFit::Cover)
                    .into_any_element(),
                None => Icon::new(IconName::Film)
                    .size_5()
                    .text_color(cx.theme().muted_foreground)
                    .into_any_element(),
            });
        let actions = h_flex()
            .flex_none()
            .gap_1()
            .child(
                Button::new("play-last")
                    .outline()
                    .icon(IconName::Play)
                    .label(t.play)
                    .on_click(move |_, _, _| {
                        let _ = platform::open(&play);
                    }),
            )
            .child(
                Button::new("show-last")
                    .ghost()
                    .icon(IconName::FolderOpen)
                    .tooltip(t.show_folder)
                    .on_click(move |_, _, _| {
                        let _ = platform::show_in_folder(&show);
                    }),
            );
        Some(
            h_flex()
                .p_2()
                .pr_4()
                .gap_5()
                .rounded(cx.theme().radius_lg)
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().popover)
                .child(picture)
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_1()
                        .child(muted(t.last_saved, cx))
                        .child(div().font_weight(FontWeight::MEDIUM).child(name)),
                )
                .child(actions),
        )
    }
}
