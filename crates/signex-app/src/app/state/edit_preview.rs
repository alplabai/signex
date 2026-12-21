//! The edit preview of a sheet (`preview_edits`): what an agent's edit list
//! would add, change and remove, held beside the sheet and never in it. It
//! lasts until the sheet changes, its engine is dropped (a close) or
//! `clear_preview` takes it away; a rename moves it. See
//! `docs/AGENT_EDITS.md`, "Previews".

use std::path::Path;
use std::sync::Arc;

use super::DocumentState;
use crate::app::core::edit_preview::EditPreview;
use crate::canvas::preview_layer::{GhostDiff, PendingGhost};

/// The preview keeps the ghost's parts (domain and std types, so the state
/// stays UI-free); the canvas builds its [`PendingGhost`] from them, sharing
/// the same `Arc`s.
impl EditPreview {
    /// The preview of `diff`, made on the sheet at `base_revision`.
    pub(crate) fn of(base_revision: u64, diff: GhostDiff) -> Self {
        #[cfg(test)]
        let added = diff.added.clone();
        let PendingGhost { sheet, ids } = PendingGhost::of(diff);
        Self {
            base_revision,
            sheet,
            ids,
            #[cfg(test)]
            added,
        }
    }
}

impl DocumentState {
    /// Show `preview` on the sheet at `path`, in place of any it showed.
    pub(crate) fn show_preview(&mut self, path: &Path, preview: EditPreview) {
        self.agent_edits
            .previews
            .insert(path.to_path_buf(), preview);
    }

    /// Take the preview of the sheet at `path` away; whether one was shown.
    pub(crate) fn clear_preview_at(&mut self, path: &Path) -> bool {
        self.agent_edits.previews.remove(path).is_some()
    }

    /// Drop the preview of every sheet whose path satisfies `gone`: the
    /// sheets' engines were dropped, so no canvas can show them again.
    pub(crate) fn forget_previews_where(&mut self, gone: impl Fn(&Path) -> bool) {
        self.agent_edits.previews.retain(|path, _| !gone(path));
    }

    /// The sheet at `old` is now at `new` and is the same sheet: its preview
    /// goes with it. One left at `new` by another sheet would show on this
    /// one, so it goes.
    pub(crate) fn rekey_preview(&mut self, old: &Path, new: &Path) {
        if old == new {
            return;
        }
        let moved = self.agent_edits.previews.remove(old);
        self.agent_edits.previews.remove(new);
        if let Some(preview) = moved {
            self.agent_edits.previews.insert(new.to_path_buf(), preview);
        }
    }

    /// The preview of the sheet at `path`, while the sheet is still at the
    /// revision it was made on.
    pub(crate) fn live_preview(&self, path: &Path) -> Option<&EditPreview> {
        let preview = self.agent_edits.previews.get(path)?;
        let engine = self.engines.get(path)?;
        (engine.revision() == preview.base_revision).then_some(preview)
    }

    /// Take the engine of the sheet at `path` out of the engines, for a
    /// preview to stand a copy in its place (`swap_engine` puts it back).
    pub(crate) fn take_engine(&mut self, path: &Path) -> Option<signex_engine::Engine> {
        self.engines.remove(path)
    }

    /// Put `engine` as the engine of the sheet at `path`; the one it
    /// replaced, if any.
    pub(crate) fn swap_engine(
        &mut self,
        path: &Path,
        engine: signex_engine::Engine,
    ) -> Option<signex_engine::Engine> {
        self.engines.insert(path.to_path_buf(), engine)
    }

    /// The ghost the canvas of the sheet at `path` draws.
    pub(crate) fn pending_ghost(&self, path: &Path) -> Option<PendingGhost> {
        self.live_preview(path).map(|preview| PendingGhost {
            sheet: Arc::clone(&preview.sheet),
            ids: Arc::clone(&preview.ids),
        })
    }
}
