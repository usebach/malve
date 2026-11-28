//! Small pieces shared by the pages and the menu, so every page is built from
//! the same few shapes: a page header, frames with an inset panel, rows inside
//! them, segmented choices and key caps.

use gpui_kit::component::{ActiveTheme, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::theme;

/// The width pages keep their content to, so lines stay readable on a wide
/// window.
pub const PAGE_WIDTH: f32 = 760.0;

/// The title of a page with its actions on the right.
pub fn page_header(title: impl Into<SharedString>, actions: impl IntoElement) -> Div {
    h_flex()
        .h(px(36.0))
        .justify_between()
        .gap_3()
        .child(
            div()
                .text_size(px(20.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.into()),
        )
        .child(actions)
}

/// A frame: a heading on the frame itself and the content sunk into a panel
/// below it. The same shape as coss ui's frames.
pub fn frame(
    title: impl Into<SharedString>,
    aside: Option<AnyElement>,
    panel: impl IntoElement,
    cx: &App,
) -> Div {
    v_flex()
        .p_1()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .child(
            h_flex()
                .min_h(px(36.0))
                .px_3()
                .pt_1()
                .pb_1p5()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .child(title.into()),
                )
                .children(aside),
        )
        .child(panel)
}

/// The sunken part of a frame.
pub fn panel(cx: &App) -> Div {
    v_flex()
        .rounded(px(9.0))
        .border_1()
        .border_color(cx.theme().border)
        .bg(theme::inset(cx))
}

/// Rows stacked with a thin line between them.
pub fn rows(items: impl IntoIterator<Item = AnyElement>, cx: &App) -> Div {
    let border = cx.theme().border;
    let rows = items.into_iter().enumerate().map(|(index, row)| {
        div()
            .when(index > 0, |d| d.border_t_1().border_color(border))
            .child(row)
    });
    panel(cx).children(rows)
}

/// A label on the left and its control on the right.
pub fn row(label: impl Into<SharedString>, control: impl IntoElement) -> Div {
    h_flex()
        .min_h(px(52.0))
        .px_4()
        .py_2()
        .gap_6()
        .justify_between()
        .child(div().flex_none().text_sm().child(label.into()))
        .child(h_flex().min_w_0().justify_end().child(control))
}

/// The column a page's content stands in: centred, with room around it.
pub fn page() -> Div {
    v_flex()
        .w_full()
        .max_w(px(PAGE_WIDTH))
        .mx_auto()
        .gap_4()
        .px_8()
        .pt_6()
        .pb_8()
}

/// A bordered block with a heading.
pub fn card(title: impl Into<SharedString>, cx: &App) -> Div {
    v_flex()
        .gap_3()
        .p_4()
        .rounded_lg()
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title.into()))
}

/// A label above a control.
pub fn field(label: impl Into<SharedString>, control: impl IntoElement, cx: &App) -> Div {
    v_flex().gap_1p5().child(muted(label, cx)).child(control)
}

/// Malve's mark: a record dot on a mallow-coloured tile.
pub fn mark(cx: &App) -> Div {
    div()
        .size(px(16.0))
        .flex_none()
        .rounded(px(5.0))
        .bg(theme::live(cx))
        .flex()
        .items_center()
        .justify_center()
        .child(div().size(px(6.0)).rounded_full().bg(cx.theme().background))
}

/// Text in the quieter colour.
pub fn muted(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// One choice out of a few, as a segmented control.
pub fn choice<T: Clone + PartialEq + 'static, V: 'static>(
    id: &'static str,
    options: impl IntoIterator<Item = (T, SharedString)>,
    selected: &T,
    pick: impl Fn(&mut V, T, &mut Context<V>) + Clone + 'static,
    cx: &mut Context<V>,
) -> Div {
    let (quiet, text, raised, border) = (
        cx.theme().muted_foreground,
        cx.theme().foreground,
        theme::raised(cx),
        cx.theme().border,
    );
    let segments = options
        .into_iter()
        .enumerate()
        .map(|(index, (value, label))| {
            let active = value == *selected;
            let pick = pick.clone();
            div()
                .id((id, index))
                .h(px(26.0))
                .px_2p5()
                .flex()
                .items_center()
                .rounded(px(6.0))
                .text_sm()
                .border_1()
                .cursor_pointer()
                .map(|d| {
                    if active {
                        d.bg(raised).border_color(border).text_color(text)
                    } else {
                        d.border_color(transparent_black())
                            .text_color(quiet)
                            .hover(|d| d.text_color(text))
                    }
                })
                .child(label)
                .on_click(cx.listener(move |view, _, _, cx| {
                    pick(view, value.clone(), cx);
                    cx.notify();
                }))
        });
    h_flex()
        .flex_wrap()
        .p(px(2.0))
        .gap(px(2.0))
        .rounded(px(8.0))
        .bg(theme::inset(cx))
        .border_1()
        .border_color(border)
        .children(segments)
}

/// A key combination as it looks on a keyboard.
pub fn key(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .h(px(20.0))
        .px_1p5()
        .flex()
        .items_center()
        .rounded(px(5.0))
        .border_1()
        .border_color(cx.theme().input)
        .bg(theme::raised(cx))
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// A number with its name below, for figures read at a glance.
pub fn stat(label: impl Into<SharedString>, value: impl Into<SharedString>, cx: &App) -> Div {
    v_flex()
        .gap_0p5()
        .child(muted(label, cx).text_xs())
        .child(div().text_sm().child(value.into()))
}

/// `75.4` seconds as `1:15`.
pub fn clock(seconds: f64) -> String {
    let total = seconds.max(0.0).round() as u64;
    match total / 3600 {
        0 => format!("{}:{:02}", total / 60, total % 60),
        hours => format!("{hours}:{:02}:{:02}", total / 60 % 60, total % 60),
    }
}

pub fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1e6)
}

#[cfg(test)]
mod tests {
    // Not `super::*`: GPUI has its own `test` macro.
    use super::clock;

    #[test]
    fn formats_times() {
        assert_eq!(clock(0.4), "0:00");
        assert_eq!(clock(75.4), "1:15");
        assert_eq!(clock(3725.0), "1:02:05");
    }
}
