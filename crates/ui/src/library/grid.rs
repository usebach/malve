//! The grid of clip previews.

use chrono::{DateTime, Local};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::{ClipFile, LibraryPage};
use crate::platform;
use crate::widgets::{clock, megabytes, muted};

pub const CARD_WIDTH: f32 = 232.0;
const PICTURE_HEIGHT: f32 = 130.0;

impl LibraryPage {
    /// The preview of a clip, or a film symbol while there is none.
    pub(crate) fn picture(&self, clip: &ClipFile, width: f32, cx: &App) -> Div {
        let height = width * PICTURE_HEIGHT / CARD_WIDTH;
        let frame = div()
            .w(px(width))
            .h(px(height))
            .rounded_md()
            .overflow_hidden()
            .bg(cx.theme().secondary)
            .flex()
            .items_center()
            .justify_center();
        match self.preview(clip) {
            Some(image) => frame.child(img(image).size_full().object_fit(ObjectFit::Cover)),
            None => frame.child(
                Icon::new(IconName::Film)
                    .size_8()
                    .text_color(cx.theme().muted_foreground),
            ),
        }
    }

    fn card(&self, index: usize, clip: &ClipFile, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = self.selection.as_ref().is_some_and(|s| s.path == clip.path);
        let date: DateTime<Local> = clip.modified.into();
        let length = clip
            .duration
            .map(|d| format!("{} · ", clock(d.as_secs_f64())))
            .unwrap_or_default();
        let path = clip.path.clone();
        v_flex()
            .id(("clip", index))
            .w(px(CARD_WIDTH + 12.0))
            .p_1p5()
            .gap_1()
            .rounded_lg()
            .border_1()
            .border_color(if selected {
                cx.theme().primary
            } else {
                transparent_black()
            })
            .hover(|d| d.bg(cx.theme().secondary))
            .cursor_pointer()
            .child(self.picture(clip, CARD_WIDTH, cx))
            .child(
                div()
                    .text_sm()
                    .w(px(CARD_WIDTH))
                    .truncate()
                    .child(clip.name.clone()),
            )
            .child(muted(
                format!(
                    "{length}{} · {}",
                    megabytes(clip.bytes),
                    date.format("%d.%m.%Y %H:%M")
                ),
                cx,
            ))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                // A double click plays, a single one shows the details.
                if event.click_count() >= 2
                    && let Err(reason) = platform::open(&path)
                {
                    this.say(reason, cx);
                }
                this.select(path.clone(), window, cx);
            }))
    }

    pub(crate) fn grid(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.texts;
        let folder = self.folder.clone();
        let header = h_flex()
            .justify_between()
            .px_4()
            .pt_4()
            .gap_2()
            .child(div().font_weight(FontWeight::SEMIBOLD).child(t.nav_library))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("refresh")
                            .small()
                            .ghost()
                            .icon(IconName::RefreshCw)
                            .label(t.refresh)
                            .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
                    )
                    .child(
                        Button::new("folder")
                            .small()
                            .outline()
                            .icon(IconName::FolderOpen)
                            .label(t.open_folder)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                // The folder exists once the first clip does.
                                let _ = std::fs::create_dir_all(&folder);
                                if let Err(reason) = platform::open(&folder) {
                                    this.say(reason, cx);
                                }
                            })),
                    ),
            );
        let body = match &self.clips {
            None => muted(t.loading, cx).p_4().into_any_element(),
            Some(clips) if clips.is_empty() => muted(t.library_empty, cx).p_4().into_any_element(),
            Some(clips) => {
                let cards: Vec<_> = clips
                    .clone()
                    .iter()
                    .enumerate()
                    .map(|(index, clip)| self.card(index, clip, cx).into_any_element())
                    .collect();
                h_flex()
                    .flex_wrap()
                    .items_start()
                    .gap_2()
                    .p_3()
                    .children(cards)
                    .into_any_element()
            }
        };
        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .gap_1()
            .child(header)
            .children(
                self.message
                    .clone()
                    .map(|message| muted(message, cx).px_4()),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(div().size_full().overflow_y_scrollbar().child(body)),
            )
    }
}
