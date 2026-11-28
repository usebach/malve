//! The clip library: a grid of previews with the selected clip beside it.

pub(crate) mod clips;
mod detail;
mod grid;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use gpui_kit::component::input::InputState;
use gpui_kit::component::slider::SliderState;
use gpui_kit::prelude::*;
use gpui_kit::*;
use malve_core::settings::Settings;

pub use clips::ClipFile;

use crate::recorder::Recorder;
use crate::text::Texts;

/// Previews kept in memory, newest clips first.
const MAX_PREVIEWS: usize = 150;

/// The clip being looked at, with the controls to edit it.
pub struct Selection {
    pub path: PathBuf,
    pub name: Entity<InputState>,
    pub start: Entity<SliderState>,
    pub end: Entity<SliderState>,
    /// The first click on delete only asks.
    pub confirm_delete: bool,
    pub _changes: [Subscription; 2],
}

pub struct LibraryPage {
    pub(crate) texts: &'static Texts,
    config: PathBuf,
    pub(crate) folder: PathBuf,
    /// `None` until the folder has been read once.
    pub(crate) clips: Option<Vec<ClipFile>>,
    /// Keyed by file and its age, so a replaced file gets a new preview.
    pub(crate) previews: HashMap<(PathBuf, SystemTime), Option<Arc<RenderImage>>>,
    pub(crate) selection: Option<Selection>,
    pub(crate) message: Option<SharedString>,
    seen_saves: u64,
    loading: Task<()>,
    _observe: Subscription,
}

impl LibraryPage {
    pub fn new(
        recorder: Entity<Recorder>,
        config: PathBuf,
        texts: &'static Texts,
        cx: &mut Context<Self>,
    ) -> Self {
        // A clip saved while the library is open appears by itself.
        let observe = cx.observe(&recorder, |this: &mut Self, recorder, cx| {
            let saves = recorder.read(cx).status.as_ref().map(|s| s.saved_count);
            if let Some(saves) = saves
                && saves != this.seen_saves
            {
                this.seen_saves = saves;
                this.refresh(cx);
            }
        });
        let mut page = Self {
            texts,
            config,
            folder: PathBuf::new(),
            clips: None,
            previews: HashMap::new(),
            selection: None,
            message: None,
            seen_saves: 0,
            loading: Task::ready(()),
            _observe: observe,
        };
        page.refresh(cx);
        page
    }

    /// Reads the folder again, then loads missing previews one by one.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let folder = Settings::load_or_create(&self.config).and_then(|s| s.output_folder());
        match folder {
            Ok(folder) => self.folder = folder,
            Err(reason) => self.message = Some(reason.into()),
        }
        let folder = self.folder.clone();
        // Replacing the task cancels an older refresh.
        self.loading = cx.spawn(async move |this, cx| {
            let found = cx
                .background_spawn(async move { clips::scan(&folder) })
                .await;
            let Ok(missing) = this.update(cx, |this, cx| this.set_clips(found, cx)) else {
                return;
            };
            for (path, modified) in missing {
                let file = path.clone();
                let preview = cx
                    .background_spawn(async move { clips::preview(&file) })
                    .await;
                let stored = this.update(cx, |this, cx| {
                    this.previews.insert((path, modified), preview);
                    cx.notify();
                });
                if stored.is_err() {
                    return;
                }
            }
        });
    }

    /// Takes the new list and says which previews are still to be loaded.
    fn set_clips(
        &mut self,
        found: Vec<ClipFile>,
        cx: &mut Context<Self>,
    ) -> Vec<(PathBuf, SystemTime)> {
        let wanted: Vec<(PathBuf, SystemTime)> = found
            .iter()
            .take(MAX_PREVIEWS)
            .map(|c| (c.path.clone(), c.modified))
            .collect();
        // Pictures of clips that are gone also leave the GPU's atlas.
        let stale: Vec<_> = self
            .previews
            .keys()
            .filter(|key| !wanted.contains(key))
            .cloned()
            .collect();
        for key in stale {
            if let Some(Some(image)) = self.previews.remove(&key) {
                cx.drop_image(image, None);
            }
        }
        if let Some(selection) = &self.selection
            && !found.iter().any(|c| c.path == selection.path)
        {
            self.selection = None;
        }
        self.clips = Some(found);
        cx.notify();
        wanted
            .into_iter()
            .filter(|key| !self.previews.contains_key(key))
            .collect()
    }

    pub(crate) fn clip(&self, path: &PathBuf) -> Option<&ClipFile> {
        self.clips.as_ref()?.iter().find(|c| &c.path == path)
    }

    pub(crate) fn preview(&self, clip: &ClipFile) -> Option<Arc<RenderImage>> {
        let key = (clip.path.clone(), clip.modified);
        self.previews.get(&key).cloned().flatten()
    }

    pub(crate) fn say(&mut self, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.message = Some(message.into());
        cx.notify();
    }
}

impl Render for LibraryPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The grid takes what the details panel leaves.
        let panel = if self.selection.is_some() {
            detail::PANEL
        } else {
            0.0
        };
        let width = f32::from(window.viewport_size().width) - panel;
        div()
            .size_full()
            .flex()
            .child(self.grid(width, cx))
            .children(self.detail(cx))
    }
}
