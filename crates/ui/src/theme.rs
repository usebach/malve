//! Every colour of the interface. Views only use theme tokens, plus the few
//! named here that GPUI Kit has no token for.

use gpui_kit::component::ActiveTheme;
use gpui_kit::component::theme::{Theme, ThemeMode};
use gpui_kit::*;

/// The colour of a mallow flower, which "Malve" is the German name of. It
/// marks only what is live: the replay buffer filling up.
const MAUVE: u32 = 0xb48cd2;

/// Neutral greys from the window background up to the brightest text. The
/// steps are small on purpose: surfaces are told apart by thin lines, not by
/// strong contrast.
const CANVAS: u32 = 0x0e0e10;
const SURFACE: u32 = 0x161618;
const INSET: u32 = 0x111113;
const RAISED: u32 = 0x1d1d20;
const HOVER: u32 = 0x232327;
const PRESSED: u32 = 0x2a2a2f;
const LINE: u32 = 0x222225;
const FIELD: u32 = 0x2c2c31;
const QUIET: u32 = 0x8b8b93;
const TEXT: u32 = 0xededf0;
const RED: u32 = 0xf0605d;

/// The interface font that ships with Windows 11. Systems without it fall
/// back to GPUI's own system font.
const FONT: &str = "Segoe UI Variable Text";

fn colour(hex: u32) -> Hsla {
    rgb(hex).into()
}

pub fn apply(cx: &mut App) {
    Theme::change(ThemeMode::Dark, None, cx);
    // `update` also refreshes the tokens that buttons paint with.
    Theme::update(cx, edit);
}

fn edit(theme: &mut Theme) {
    if cfg!(windows) {
        theme.font_family = FONT.into();
    }
    theme.font_size = px(18.0);
    theme.radius = px(8.0);
    theme.radius_lg = px(12.0);
    theme.shadow = false;

    let c = &mut theme.colors;
    c.background = colour(CANVAS);
    c.foreground = colour(TEXT);
    c.sidebar = colour(CANVAS);
    c.sidebar_foreground = colour(TEXT);
    c.sidebar_border = colour(LINE);
    c.sidebar_accent = colour(RAISED);
    c.sidebar_accent_foreground = colour(TEXT);
    c.title_bar = colour(CANVAS);
    c.title_bar_border = colour(CANVAS);
    c.popover = colour(SURFACE);
    c.popover_foreground = colour(TEXT);
    c.group_box = colour(SURFACE);
    c.secondary = colour(RAISED);
    c.secondary_hover = colour(HOVER);
    c.secondary_active = colour(PRESSED);
    c.secondary_foreground = colour(TEXT);
    c.muted = colour(RAISED);
    c.muted_foreground = colour(QUIET);
    c.accent = colour(HOVER);
    c.accent_foreground = colour(TEXT);
    c.border = colour(LINE);
    c.input = colour(FIELD);
    c.ring = colour(0x5c5c66);
    c.selection = colour(MAUVE).opacity(0.35);
    c.caret = colour(TEXT);

    // The main action is light on dark, like the text, not coloured.
    c.primary = colour(TEXT);
    c.primary_hover = colour(0xffffff);
    c.primary_active = colour(0xd6d6da);
    c.primary_foreground = colour(CANVAS);
    c.button_primary = colour(TEXT);
    c.button_primary_hover = colour(0xffffff);
    c.button_primary_active = colour(0xd6d6da);
    c.button_primary_foreground = colour(CANVAS);
    c.button = colour(RAISED);
    c.button_hover = colour(HOVER);
    c.button_active = colour(PRESSED);
    c.button_foreground = colour(TEXT);
    c.button_secondary = colour(RAISED);
    c.button_secondary_hover = colour(HOVER);
    c.button_secondary_active = colour(PRESSED);
    c.button_secondary_foreground = colour(TEXT);

    c.danger = colour(RED);
    c.danger_hover = colour(0xf47774);
    c.danger_active = colour(0xd94f4c);
    c.danger_foreground = colour(0xffffff);
    c.button_danger = colour(RED);
    c.button_danger_hover = colour(0xf47774);
    c.button_danger_active = colour(0xd94f4c);
    c.button_danger_foreground = colour(0xffffff);
    c.warning = colour(0xe8b25c);

    c.switch = colour(FIELD);
    c.switch_thumb = colour(TEXT);
    c.slider_bar = colour(TEXT);
    c.slider_thumb = colour(TEXT);
    c.progress_bar = colour(MAUVE);
    c.scrollbar = colour(CANVAS).opacity(0.0);
    c.scrollbar_thumb = colour(0x3a3a40);
    c.scrollbar_thumb_hover = colour(0x4a4a52);
    c.list_hover = colour(HOVER);
    c.list_active = colour(RAISED);
    c.list_active_border = colour(LINE);
}

/// The brand colour, for what is live.
pub fn live(_: &App) -> Hsla {
    colour(MAUVE)
}

/// The sunken area inside a frame.
pub fn inset(_: &App) -> Hsla {
    colour(INSET)
}

/// A surface lifted above the frame, such as the chosen segment.
pub fn raised(cx: &App) -> Hsla {
    cx.theme().secondary
}
