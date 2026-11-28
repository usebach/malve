//! Every colour of the interface. Views only use theme tokens.

use gpui_kit::component::theme::{Theme, ThemeMode};
use gpui_kit::*;

/// The colour of a mallow flower, which "Malve" is the German name of.
const MAUVE: u32 = 0xb07cc6;

pub fn apply(cx: &mut App) {
    Theme::change(ThemeMode::Dark, None, cx);
    // `update` also refreshes the tokens that buttons paint with.
    Theme::update(cx, edit);
}

fn edit(theme: &mut Theme) {
    let colour = |hex: u32| -> Hsla { rgb(hex).into() };
    theme.colors.background = colour(0x121114);
    theme.colors.sidebar = colour(0x18161b);
    theme.colors.popover = colour(0x1c1a20);
    theme.colors.secondary = colour(0x232027);
    theme.colors.secondary_hover = colour(0x2d2933);
    theme.colors.secondary_active = colour(0x36313d);
    theme.colors.muted = colour(0x232027);
    theme.colors.muted_foreground = colour(0x9d96a6);
    theme.colors.foreground = colour(0xefecf2);
    theme.colors.border = colour(0x2f2b35);
    theme.colors.input = colour(0x3a3542);
    theme.colors.primary = colour(MAUVE);
    theme.colors.primary_hover = colour(0xbd8dd1);
    theme.colors.primary_active = colour(0x9d6ab3);
    theme.colors.primary_foreground = colour(0x1a1020);
    theme.colors.accent = colour(0x2d2933);
    theme.colors.ring = colour(MAUVE);
    theme.colors.slider_bar = colour(MAUVE);
    theme.colors.switch = colour(0x3a3542);
    theme.colors.button_primary = colour(MAUVE);
    theme.colors.button_primary_hover = colour(0xbd8dd1);
    theme.colors.button_primary_active = colour(0x9d6ab3);
    theme.colors.button_primary_foreground = colour(0x1a1020);
}
