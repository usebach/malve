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
use super::{ClipFile, LibraryPage, Selection};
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

    fn detail_actions(&self, clip: &ClipFile, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        let (play, show) = (clip.path.clone(), clip.path.clone());
        h_flex()
            .gap_2()
            .child(
                Button::new("play")
                    .primary()
                    .icon(IconName::Play)
                    .label(t.play)
                    .flex_1()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Err(reason) = platform::open(&play) {
                            this.say(reason, cx);
                        }
                    })),
            )
            .child(
                Button::new("show")
                    .outline()
                    .icon(IconName::FolderOpen)
                    .tooltip(t.show_folder)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Err(reason) = platform::show_in_folder(&show) {
                            this.say(reason, cx);
                        }
                    })),
            )
    }

    fn rename_section(&self, selection: &Selection, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        section(t.rename, None, cx).child(
            h_flex()
                .gap_2()
                .child(div().flex_1().child(Input::new(&selection.name).small()))
                .child(
                    Button::new("rename")
                        .outline()
                        .small()
                        .icon(IconName::Check)
                        .tooltip(t.rename)
                        .on_click(cx.listener(|this, _, window, cx| this.rename(window, cx))),
                ),
        )
    }

    fn trim_section(&self, selection: &Selection, cx: &mut Context<Self>) -> Div {
        let t = self.texts;
        let (from, to) = (seconds(&selection.start, cx), seconds(&selection.end, cx));
        let range = format!("{} – {}", clock(from.into()), clock(to.into()));
        let slider = |label: &'static str, state: &Entity<SliderState>, cx: &App| {
            v_flex()
                .gap_1p5()
                .child(muted(label, cx).text_xs())
                .child(Slider::new(state))
        };
        section(t.trim_title, Some(range), cx)
            .child(slider(t.trim_start, &selection.start, cx))
            .child(slider(t.trim_end, &selection.end, cx))
            .child(
                Button::new("trim")
                    .outline()
                    .small()
                    .w_full()
                    .icon(IconName::Scissors)
                    .label(t.trim_save)
                    .tooltip(t.trim_note)
                    .on_click(cx.listener(|this, _, _, cx| this.trim(cx))),
            )
    }

    pub(crate) fn detail(&mut self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let t = self.texts;
        let selection = self.selection.as_ref()?;
        let clip = self.clip(&selection.path)?.clone();
        let confirm = selection.confirm_delete;
        let rename = self.rename_section(selection, cx);
        let trim = clip.duration.map(|_| self.trim_section(selection, cx));
        let delete = Button::new("delete")
            .small()
            .w_full()
            .map(|b| if confirm { b.danger() } else { b.ghost() })
            .icon(IconName::Trash)
            .label(if confirm { t.delete_confirm } else { t.delete })
            .on_click(cx.listener(|this, _, _, cx| this.delete(cx)));
        let header = h_flex()
            .h(px(52.0))
            .flex_none()
            .pl_4()
            .pr_2()
            .gap_2()
            .justify_between()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .truncate()
                    .child(clip.name.clone()),
            )
            .child(
                Button::new("close-detail")
                    .ghost()
                    .small()
                    .icon(IconName::X)
                    .accessibility_label(t.close)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.selection = None;
                        cx.notify();
                    })),
            );
        let body = v_flex()
            .gap_5()
            .p_4()
            .child(self.picture(&clip, PANEL - 32.0, cx))
            .child(self.detail_actions(&clip, cx))
            .child(rename)
            .children(trim)
            .child(
                div()
                    .pt_3()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .child(delete),
            );
        Some(
            v_flex()
                .w(px(PANEL))
                .h_full()
                .flex_none()
                .border_l_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().popover)
                .child(header)
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .child(div().size_full().overflow_y_scrollbar().child(body)),
                ),
        )
    }
}

/// A heading with an optional value on the right, above the controls.
fn section(title: &'static str, value: Option<String>, cx: &App) -> Div {
    v_flex().gap_2p5().child(
        h_flex()
            .justify_between()
            .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(title))
            .children(value.map(|v| muted(v, cx).text_xs())),
    )
}
