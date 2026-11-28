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
use crate::widgets::{clock, megabytes, muted, page_header};

/// The narrowest a card may get before the grid drops a column.
const MIN_CARD: f32 = 300.0;
/// Space the window keeps beside the grid: the sidebar, the pane's margin
/// and the grid's own padding.
const AROUND_GRID: f32 = 240.0 + 12.0 + 2.0 * 40.0;

/// How many columns of cards fit in `width` pixels of window.
pub fn columns(width: f32) -> u16 {
    let room = (width - AROUND_GRID).max(MIN_CARD);
    ((room / MIN_CARD).floor() as u16).clamp(1, 8)
}

impl LibraryPage {
    /// The preview of a clip, or a film symbol while there is none.
    pub(crate) fn picture(&self, clip: &ClipFile, cx: &App) -> Div {
        let frame = div()
            .relative()
            .w_full()
            .aspect_ratio(16.0 / 9.0)
            .rounded(px(8.0))
            .overflow_hidden()
            .bg(cx.theme().secondary)
            .flex()
            .items_center()
            .justify_center();
        let frame = match self.preview(clip) {
            Some(image) => frame.child(
                img(image)
                    .size_full()
                    .rounded(px(8.0))
                    .object_fit(ObjectFit::Cover),
            ),
            None => frame.child(
                Icon::new(IconName::Film)
                    .size_6()
                    .text_color(cx.theme().muted_foreground),
            ),
        };
        // The length sits on the picture, where video players show it.
        frame.children(clip.duration.map(|d| {
            div()
                .absolute()
                .right(px(6.0))
                .bottom(px(6.0))
                .px_1p5()
                .rounded(px(5.0))
                .bg(black().opacity(0.72))
                .text_xs()
                .text_color(white())
                .child(clock(d.as_secs_f64()))
        }))
    }

    fn card(&self, index: usize, clip: &ClipFile, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = self.selection.as_ref().is_some_and(|s| s.path == clip.path);
        let date: DateTime<Local> = clip.modified.into();
        let path = clip.path.clone();
        let (ring, hover) = (cx.theme().foreground.opacity(0.7), cx.theme().secondary);
        v_flex()
            .id(("clip", index))
            .min_w_0()
            .p_1p5()
            .gap_2()
            .rounded(px(12.0))
            .border_1()
            .cursor_pointer()
            .map(|d| {
                if selected {
                    d.border_color(ring).bg(hover)
                } else {
                    d.border_color(transparent_black()).hover(|d| d.bg(hover))
                }
            })
            .child(self.picture(clip, cx))
            .child(
                v_flex()
                    .px_1()
                    .pb_0p5()
                    .gap_0p5()
                    .child(div().truncate().child(clip.name.clone()))
                    .child(
                        muted(
                            format!(
                                "{}  ·  {}",
                                date.format("%d.%m.%Y %H:%M"),
                                megabytes(clip.bytes)
                            ),
                            cx,
                        )
                        .text_xs(),
                    ),
            )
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

    /// What an empty library shows: where clips come from and the folder.
    fn empty(&self, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_3()
            .pb_16()
            .child(
                div()
                    .size_10()
                    .rounded(px(10.0))
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().popover)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        Icon::new(IconName::Film)
                            .size_5()
                            .text_color(cx.theme().muted_foreground),
                    ),
            )
            .child(muted(t.library_empty, cx))
    }

    fn folder_button(&self, cx: &mut Context<Self>) -> Button {
        let folder = self.folder.clone();
        Button::new("folder")
            .small()
            .outline()
            .icon(IconName::FolderOpen)
            .label(self.texts.open_folder)
            .on_click(cx.listener(move |this, _, _, cx| {
                // The folder exists once the first clip does.
                let _ = std::fs::create_dir_all(&folder);
                if let Err(reason) = platform::open(&folder) {
                    this.say(reason, cx);
                }
            }))
    }

    pub(crate) fn grid(&mut self, width: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.texts;
        let count = self.clips.as_ref().map_or(0, Vec::len);
        let actions = h_flex()
            .gap_1()
            .child(
                Button::new("refresh")
                    .small()
                    .ghost()
                    .icon(IconName::RefreshCw)
                    .tooltip(t.refresh)
                    .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
            )
            .child(self.folder_button(cx));
        let title = h_flex()
            .gap_2()
            .items_baseline()
            .child(t.nav_library)
            .when(count > 0, |d| d.child(muted(count.to_string(), cx)));
        let header = div()
            .px_10()
            .pt_10()
            .pb_4()
            .child(page_header(title, actions));
        let body = match &self.clips {
            None => muted(t.loading, cx).px_10().into_any_element(),
            Some(clips) if clips.is_empty() => self.empty(cx).into_any_element(),
            Some(clips) => {
                let cards: Vec<_> = clips
                    .clone()
                    .iter()
                    .enumerate()
                    .map(|(index, clip)| self.card(index, clip, cx).into_any_element())
                    .collect();
                div()
                    .size_full()
                    .overflow_y_scrollbar()
                    .child(
                        div()
                            .grid()
                            .grid_cols(columns(width))
                            .gap_3()
                            .px(px(34.0))
                            .pb_10()
                            .children(cards),
                    )
                    .into_any_element()
            }
        };
        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(header)
            .children(self.message.clone().map(|message| {
                div()
                    .mx_10()
                    .mb_2()
                    .px_3()
                    .py_2()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().popover)
                    .text_sm()
                    .child(message)
            }))
            .child(div().flex_1().min_h_0().child(body))
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: GPUI has its own `test` macro.
    use super::columns;

    #[test]
    fn fits_columns_to_the_window() {
        assert_eq!(columns(400.0), 1);
        assert_eq!(columns(1280.0), 3);
        assert_eq!(columns(2560.0), 7);
    }
}
