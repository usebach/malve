//! The settings being edited: choices live in a draft, typed values in text
//! fields, and both are checked together when saving.

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::*;
use malve_core::settings::Settings;

use super::SettingsPage;

/// The first part of `capture.source`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    Primary,
    Display(usize),
    Window,
}

pub fn source_of(settings: &Settings) -> (SourceKind, String) {
    let text = settings.capture.source.trim();
    if let Some(title) = text.strip_prefix("window:") {
        return (SourceKind::Window, title.to_string());
    }
    let display = text.strip_prefix("display:").and_then(|n| n.parse().ok());
    (
        display.map_or(SourceKind::Primary, SourceKind::Display),
        String::new(),
    )
}

pub fn source_text(kind: SourceKind, window_title: &str) -> String {
    match kind {
        SourceKind::Primary => "primary".into(),
        SourceKind::Display(number) => format!("display:{number}"),
        SourceKind::Window => format!("window:{}", window_title.trim()),
    }
}

pub struct Fields {
    pub window_title: Entity<InputState>,
    pub bitrate: Entity<InputState>,
    pub seconds: Entity<InputState>,
    pub memory_limit: Entity<InputState>,
    pub disk_folder: Entity<InputState>,
    pub output_folder: Entity<InputState>,
    pub file_name: Entity<InputState>,
    pub hotkey_save: Entity<InputState>,
    pub hotkey_record: Entity<InputState>,
    pub hotkey_menu: Entity<InputState>,
    pub _changes: Vec<Subscription>,
}

impl Fields {
    pub fn new(settings: &Settings, window: &mut Window, cx: &mut Context<SettingsPage>) -> Self {
        let mut changes = Vec::new();
        let mut field = |value: String, cx: &mut Context<SettingsPage>| {
            let state = cx.new(|cx| InputState::new(window, cx).default_value(value));
            changes.push(cx.subscribe(
                &state,
                |page: &mut SettingsPage, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        page.touched(cx);
                    }
                },
            ));
            state
        };
        let path = |p: &std::path::Path| p.display().to_string();
        Self {
            window_title: field(source_of(settings).1, cx),
            bitrate: field(settings.video.bitrate_mbps.to_string(), cx),
            seconds: field(settings.replay.seconds.to_string(), cx),
            memory_limit: field(settings.replay.memory_limit_mb.to_string(), cx),
            disk_folder: field(path(&settings.replay.disk_folder), cx),
            output_folder: field(path(&settings.output.folder), cx),
            file_name: field(settings.output.file_name.clone(), cx),
            hotkey_save: field(settings.hotkeys.save_clip.clone(), cx),
            hotkey_record: field(settings.hotkeys.toggle_recording.clone(), cx),
            hotkey_menu: field(settings.hotkeys.open_menu.clone(), cx),
            _changes: changes,
        }
    }

    /// The draft with the typed values filled in, or what is wrong with them.
    pub fn apply(
        &self,
        draft: &Settings,
        source: SourceKind,
        not_a_number: &str,
        cx: &App,
    ) -> Result<Settings, String> {
        let text = |state: &Entity<InputState>| state.read(cx).value().trim().to_string();
        let number = |state: &Entity<InputState>| {
            let value = text(state);
            value
                .parse::<u64>()
                .map_err(|_| format!("{not_a_number} \"{value}\""))
        };
        let mut settings = draft.clone();
        settings.capture.source = source_text(source, &text(&self.window_title));
        settings.video.bitrate_mbps = u32::try_from(number(&self.bitrate)?).unwrap_or(u32::MAX);
        settings.replay.seconds = number(&self.seconds)?;
        settings.replay.memory_limit_mb =
            usize::try_from(number(&self.memory_limit)?).unwrap_or(usize::MAX);
        settings.replay.disk_folder = text(&self.disk_folder).into();
        settings.output.folder = text(&self.output_folder).into();
        settings.output.file_name = text(&self.file_name);
        settings.hotkeys.save_clip = text(&self.hotkey_save);
        settings.hotkeys.toggle_recording = text(&self.hotkey_record);
        settings.hotkeys.open_menu = text(&self.hotkey_menu);
        // The same checks the recorder applies when it reads the file.
        settings.check()?;
        Ok(settings)
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: GPUI has its own `test` macro.
    use super::{Settings, SourceKind, source_of, source_text};

    #[test]
    fn sources_round_trip() {
        let mut settings = Settings::default();
        for (text, kind) in [
            ("primary", SourceKind::Primary),
            ("display:2", SourceKind::Display(2)),
            ("window:Game", SourceKind::Window),
        ] {
            settings.capture.source = text.into();
            let (found, title) = source_of(&settings);
            assert_eq!(found, kind);
            assert_eq!(source_text(found, &title), text);
        }
    }
}
