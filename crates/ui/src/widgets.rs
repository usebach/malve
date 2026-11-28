//! Small pieces shared by the pages and the menu.

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{ActiveTheme, Selectable, Sizable, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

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

pub fn muted(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// A label above a control.
pub fn field(label: impl Into<SharedString>, control: impl IntoElement, cx: &App) -> Div {
    v_flex().gap_1p5().child(muted(label, cx)).child(control)
}

/// One choice out of a few, as a row of buttons.
pub fn choice<T: Clone + PartialEq + 'static, V: 'static>(
    id: &'static str,
    options: impl IntoIterator<Item = (T, SharedString)>,
    selected: &T,
    pick: impl Fn(&mut V, T, &mut Context<V>) + Clone + 'static,
    cx: &mut Context<V>,
) -> Div {
    let buttons = options
        .into_iter()
        .enumerate()
        .map(|(index, (value, label))| {
            let active = value == *selected;
            let pick = pick.clone();
            Button::new((id, index))
                .label(label)
                .small()
                .selected(active)
                .map(|b| if active { b.primary() } else { b.outline() })
                .on_click(cx.listener(move |view, _, _, cx| {
                    pick(view, value.clone(), cx);
                    cx.notify();
                }))
        });
    h_flex().flex_wrap().gap_1p5().children(buttons)
}

/// A key combination as it looks on a keyboard.
pub fn key(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .px_1p5()
        .rounded_sm()
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().secondary)
        .text_xs()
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
