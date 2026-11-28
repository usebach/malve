//! `malve-ui`: the window with recording, library and settings, and with
//! `--menu` the small menu that opens over a game. The recorder keeps running
//! without it.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod library;
mod menu;
mod platform;
mod record;
mod recorder;
mod settings;
mod text;
mod theme;
mod widgets;

use std::path::PathBuf;

use gpui_kit::component::TitleBar;
use gpui_kit::*;
use malve_core::settings::Settings;

use app::{MainView, Page};

#[derive(Debug, Clone, PartialEq, Eq)]
struct Args {
    config: Option<PathBuf>,
    menu: bool,
    page: Page,
}

fn parse(mut args: impl Iterator<Item = String>) -> Args {
    let mut parsed = Args {
        config: None,
        menu: false,
        page: Page::Record,
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--config" => parsed.config = args.next().map(PathBuf::from),
            "--menu" => parsed.menu = true,
            "--page" => {
                parsed.page = match args.next().as_deref() {
                    Some("library") => Page::Library,
                    Some("settings") => Page::Settings,
                    _ => Page::Record,
                }
            }
            // A window is better than an error nobody can see.
            _ => {}
        }
    }
    parsed
}

fn main() {
    platform::init();
    let args = parse(std::env::args().skip(1));
    let Some(config) = args.config.clone().or_else(Settings::default_path) else {
        return;
    };
    // A broken file still gets a window, which explains what is wrong.
    let language = Settings::load_or_create(&config)
        .map(|s| s.app.language)
        .unwrap_or_default();
    let texts = if language.is_german(platform::system_language_is_german()) {
        &text::DE
    } else {
        &text::EN
    };

    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            theme::apply(cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            let recorder = cx.new(|cx| recorder::Recorder::new(config.clone(), cx));
            if args.menu {
                open_menu(recorder, config, texts, cx);
            } else {
                open_main(args.page, recorder, config, texts, cx);
            }
        });
}

fn open_main(
    page: Page,
    recorder: Entity<recorder::Recorder>,
    config: PathBuf,
    texts: &'static text::Texts,
    cx: &mut App,
) {
    let options = WindowOptions {
        // Clips and their previews want the room, so the window starts
        // maximised; un-maximising restores a comfortable centred size.
        window_bounds: Some(WindowBounds::Maximized(Bounds::centered(
            None,
            size(px(1280.0), px(820.0)),
            cx,
        ))),
        window_min_size: Some(size(px(900.0), px(600.0))),
        // The window draws its own title bar, so it reads as one surface.
        titlebar: Some(TitlebarOptions {
            title: Some("Malve".into()),
            ..TitleBar::title_bar_options()
        }),
        ..TitleBar::window_options()
    };
    let opened = gpui_kit::open_window(options, cx, |window, cx| {
        cx.new(|cx| MainView::new(page, recorder, config, texts, window, cx))
    });
    if opened.is_err() {
        cx.quit();
    }
    cx.activate(true);
}

fn open_menu(
    recorder: Entity<recorder::Recorder>,
    config: PathBuf,
    texts: &'static text::Texts,
    cx: &mut App,
) {
    let menu_size = size(px(menu::WIDTH), px(menu::HEIGHT));
    // Top right of the main display, clear of most game interfaces.
    let origin = cx
        .primary_display()
        .map_or(point(px(40.0), px(40.0)), |display| {
            let bounds = display.bounds();
            point(
                bounds.origin.x + bounds.size.width - menu_size.width - px(32.0),
                bounds.origin.y + px(32.0),
            )
        });
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin,
            size: menu_size,
        })),
        titlebar: None,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        focus: true,
        ..Default::default()
    };
    let opened = gpui_kit::open_window(options, cx, |window, cx| {
        cx.new(|cx| menu::Menu::new(recorder, config, texts, window, cx))
    });
    if opened.is_err() {
        return cx.quit();
    }
    cx.activate(true);
    platform::keep_own_windows_on_top();
    // The menu is for the player, not for the clip.
    platform::hide_own_windows_from_capture();
    // The permission to take the keyboard may arrive a moment later.
    cx.spawn(async move |cx| {
        for _ in 0..40 {
            platform::focus_own_windows();
            if platform::has_focus() {
                break;
            }
            cx.background_executor()
                .timer(std::time::Duration::from_millis(30))
                .await;
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    // Not `super::*`: GPUI has its own `test` macro.
    use super::{Page, parse};
    use std::path::PathBuf;

    #[test]
    fn reads_the_command_line() {
        let args = parse(
            ["--page", "library", "--config", "c.toml"]
                .map(String::from)
                .into_iter(),
        );
        assert_eq!(args.page, Page::Library);
        assert_eq!(args.config, Some(PathBuf::from("c.toml")));
        assert!(!args.menu);
        assert!(parse(["--menu"].map(String::from).into_iter()).menu);
    }
}
