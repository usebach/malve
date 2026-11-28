//! Small pieces shared by the pages and the menu.

use gpui_kit::component::{ActiveTheme, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::theme;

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
