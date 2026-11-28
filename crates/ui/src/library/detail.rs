//! The side panel of the selected clip: play, rename, trim and delete.

use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState, SliderValue};
use gpui_kit::component::{ActiveTheme, Sizable, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use malve_core::mp4;

use super::clips::{self, RenameError};
use super::{LibraryPage, Selection};
use crate::platform;
use crate::widgets::{clock, muted};

const PANEL: f32 = 320.0;

fn seconds(slider: &Entity<SliderState>, cx: &App) -> f32 {
    match slider.read(cx).value() {
        SliderValue::Single(value) | SliderValue::Range(value, _) => value,
    }
}

impl LibraryPage {
    pub(crate) fn select(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(clip) = self.clip(&path) else {
            return;
        };
        let name = clip.name.clone();
        let length = clip.duration.map_or(0.0, |d| d.as_secs_f32()).max(1.0);
        let name = cx.new(|cx| InputState::new(window, cx).default_value(name));
        let slider = |value: f32, cx: &mut Context<Self>| {
            cx.new(|_| {
                SliderState::new()
                    .min(0.0)
                    .max(length)
                    .step(1.0)
                    .default_value(value)
            })
        };
        let start = slider(0.0, cx);
        let end = slider(length, cx);
        let redraw = |slider: &Entity<SliderState>, cx: &mut Context<Self>| {
            cx.subscribe(slider, |_, _, _: &SliderEvent, cx| cx.notify())
        };
        let changes = [redraw(&start, cx), redraw(&end, cx)];
        self.selection = Some(Selection {
            path,
            name,
            start,
            end,
            confirm_delete: false,
            _changes: changes,
        });
        self.message = None;
        cx.notify();
    }

    fn rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(selection) = &self.selection else {
            return;
        };
        let path = selection.path.clone();
        let name = selection.name.read(cx).value();
        let target = match clips::renamed(&path, &name) {
            Ok(target) if target == path => return,
            Ok(target) => target,
            Err(RenameError::Invalid) => return self.say(self.texts.name_invalid, cx),
            Err(RenameError::Taken) => return self.say(self.texts.name_taken, cx),
        };
        match std::fs::rename(&path, &target) {
            Ok(()) => {
                // Show the new name at once; the refresh confirms it.
                if let Some(clip) = self
                    .clips
                    .as_mut()
                    .and_then(|c| c.iter_mut().find(|c| c.path == path))
                {
                    clip.path = target.clone();
                    clip.name = name.trim().to_string();
                }
                self.select(target, window, cx);
                self.refresh(cx);
            }
            Err(error) => self.say(error.to_string(), cx),
        }
    }

    fn trim(&mut self, cx: &mut Context<Self>) {
        let Some(selection) = &self.selection else {
            return;
        };
        let source = selection.path.clone();
        let start = Duration::from_secs_f32(seconds(&selection.start, cx).max(0.0));
        let end = Duration::from_secs_f32(seconds(&selection.end, cx).max(0.0));
        let stem = source.file_stem().unwrap_or_default().to_string_lossy();
        let mut target = source.with_file_name(format!("{stem} (trim).mp4"));
        let mut number = 2;
        while target.exists() {
            target = source.with_file_name(format!("{stem} (trim {number}).mp4"));
            number += 1;
        }
        let done = self.texts.trimmed;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { mp4::trim(&source, &target, start, end) })
                .await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(_) => this.say(done, cx),
                    Err(error) => this.say(error.to_string(), cx),
                }
                this.refresh(cx);
            });
        })
        .detach();
    }

    fn delete(&mut self, cx: &mut Context<Self>) {
        let Some(selection) = &mut self.selection else {
            return;
        };
        if !selection.confirm_delete {
            selection.confirm_delete = true;
            cx.notify();
            return;
        }
        match platform::recycle(&selection.path) {
            Ok(()) => {
                self.selection = None;
                self.refresh(cx);
            }
            Err(reason) => self.say(reason, cx),
        }
    }

    pub(crate) fn detail(&mut self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let t = self.texts;
        let selection = self.selection.as_ref()?;
        let clip = self.clip(&selection.path)?.clone();
        let (play, show) = (clip.path.clone(), clip.path.clone());
        let (from, to) = (seconds(&selection.start, cx), seconds(&selection.end, cx));
        let confirm = selection.confirm_delete;

        let actions = h_flex()
            .gap_2()
            .child(
                Button::new("play")
                    .primary()
                    .small()
                    .icon(IconName::Play)
                    .label(t.play)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Err(reason) = platform::open(&play) {
                            this.say(reason, cx);
                        }
                    })),
            )
            .child(
                Button::new("show")
                    .outline()
                    .small()
                    .icon(IconName::FolderOpen)
                    .label(t.show_folder)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Err(reason) = platform::show_in_folder(&show) {
                            this.say(reason, cx);
                        }
                    })),
            );
        let rename = h_flex()
            .gap_2()
            .child(div().flex_1().child(Input::new(&selection.name).small()))
            .child(
                Button::new("rename")
                    .outline()
                    .small()
                    .icon(IconName::Pencil)
                    .label(t.rename)
                    .on_click(cx.listener(|this, _, window, cx| this.rename(window, cx))),
            );
        let trim = clip.duration.map(|_| {
            v_flex()
                .gap_2()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(t.trim_title))
                .child(muted(
                    format!("{}: {}", t.trim_start, clock(from.into())),
                    cx,
                ))
                .child(Slider::new(&selection.start))
                .child(muted(format!("{}: {}", t.trim_end, clock(to.into())), cx))
                .child(Slider::new(&selection.end))
                .child(muted(t.trim_note, cx))
                .child(
                    h_flex().child(
                        Button::new("trim")
                            .outline()
                            .small()
                            .icon(IconName::Scissors)
                            .label(t.trim_save)
                            .on_click(cx.listener(|this, _, _, cx| this.trim(cx))),
                    ),
                )
        });
        let delete = h_flex().child(
            Button::new("delete")
                .small()
                .map(|b| if confirm { b.danger() } else { b.ghost() })
                .icon(IconName::Trash)
                .label(if confirm { t.delete_confirm } else { t.delete })
                .on_click(cx.listener(|this, _, _, cx| this.delete(cx))),
        );

        Some(
            div()
                .w(px(PANEL))
                .h_full()
                .flex_none()
                .border_l_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().popover)
                .child(
                    div().size_full().overflow_y_scrollbar().child(
                        v_flex()
                            .gap_4()
                            .p_4()
                            .child(
                                h_flex().justify_end().child(
                                    Button::new("close-detail")
                                        .ghost()
                                        .small()
                                        .icon(IconName::X)
                                        .accessibility_label(t.close)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.selection = None;
                                            cx.notify();
                                        })),
                                ),
                            )
                            .child(self.picture(&clip, PANEL - 32.0, cx))
                            .child(actions)
                            .child(rename)
                            .children(trim)
                            .child(delete),
                    ),
                ),
        )
    }
}
