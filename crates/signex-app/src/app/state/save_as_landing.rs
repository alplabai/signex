//! What the open document does once its Save As is written (ADR-0006), as
//! core operations of [`DocumentState`]: whether a sheet or a board goes on
//! in the copy, what moves with it, and what counts as saved then. Nothing
//! here runs for a write that failed: `document_landing.rs` decides that and
//! names the order of the whole landing. The app side is
//! `handlers/document_files/save_async.rs` and `board_save_as.rs`, with
//! `load_gateway.rs` for the views that follow a moved sheet.

use std::path::Path;

use super::save_as::TabInView;
use super::{DocumentState, ProjectId};
use crate::app::TabKind;

/// What the open sheet does once its copy is written.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SheetCopyEnd {
    /// It goes on in the copy. `owner` is the project that listed it, found
    /// while it is still held at its old path.
    Follows { owner: Option<ProjectId> },
    /// Its tab was switched, or the target was opened meanwhile.
    /// `target_is_open` when a tab may show what the target held before.
    Stays { target_is_open: bool },
}

/// A sheet that moved to another path and is not marked yet:
/// [`DocumentState::mark_moved_sheet`] does it once the views followed.
#[must_use]
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct MovedSheet {
    was_dirty: bool,
    is_dirty: bool,
    /// Whether the path really changed, so that views follow.
    pub(crate) left_old_path: bool,
}

/// A board that goes on in its copy.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct BoardCopied {
    /// Whether the copy holds all the board holds.
    pub(crate) holds_all: bool,
}

/// Settle the sheet `engine`, whose copy was written as it was at `revision`;
/// whether it is still unsaved.
pub(crate) fn settle_copied_sheet(engine: &mut signex_engine::Engine, revision: u64) -> bool {
    if engine.revision() == revision {
        engine.mark_saved();
        return false;
    }
    // The new file holds a snapshot the document has moved past (an undo back
    // to an older state counts), so no undo or redo step reproduces it and
    // the document is not saved.
    engine.forget_save_point();
    true
}

impl DocumentState {
    /// The copy of the sheet at `from` is written at `to`: whether the sheet
    /// goes on there. Nothing moves yet.
    pub(crate) fn sheet_copy_written(
        &self,
        from: &Path,
        to: &Path,
        in_view: TabInView<'_>,
    ) -> SheetCopyEnd {
        let is_in_front = (self.tabs.get(in_view.tab))
            .is_some_and(|tab| matches!(tab.kind, TabKind::Schematic) && tab.path == from);
        let target_is_open = self.is_copy_target_open(to, in_view.sheet);
        if !is_in_front || target_is_open {
            return SheetCopyEnd::Stays { target_is_open };
        }
        SheetCopyEnd::Follows {
            owner: self.document_project(from).map(|project| project.id),
        }
    }

    /// Move the sheet at `from`, shown by the tab at `tab`, to `to` once a
    /// Save As wrote it there. `finish` settles the engine where it is and
    /// returns whether the document is still dirty; only then is the engine
    /// moved, with no other code between its removal and its reinsertion, so
    /// a panic in `finish` leaves it at its old path. `None`, with nothing
    /// changed, when there is no such tab or sheet.
    pub(crate) fn move_sheet(
        &mut self,
        from: &Path,
        tab: usize,
        to: &Path,
        finish: impl FnOnce(&mut signex_engine::Engine) -> bool,
    ) -> Option<MovedSheet> {
        self.tabs.get(tab)?;
        let was_dirty = self.is_document_dirty(from);
        let is_dirty = finish(self.engines.get_mut(from)?);
        let mut engine = self.engines.remove(from)?;
        engine.set_path(Some(to.to_path_buf()));
        self.insert_engine(to.to_path_buf(), engine);
        if let Some(tab) = self.tabs.get_mut(tab) {
            tab.title = to.file_stem().map_or_else(
                || "Schematic".to_string(),
                |stem| stem.to_string_lossy().to_string(),
            );
            tab.path = to.to_path_buf();
        }
        let left_old_path = to != from;
        if left_old_path {
            // The old key no longer has an engine, so a lingering dirty
            // marker would make every later Save All fail on it.
            self.clear_document_dirty(from);
            self.rekey_undo_sheets(from, to);
            self.rekey_preview(from, to);
            self.forget_parked_mark(to);
            self.leaves_file(from);
        }
        Some(MovedSheet {
            was_dirty,
            is_dirty,
            left_old_path,
        })
    }

    /// The last of a move: the sheet at `to` is saved or not. Only a change
    /// is written: a dirty mark written again would count as one from outside
    /// the history and keep undo from ever clearing it.
    pub(crate) fn mark_moved_sheet(&mut self, to: &Path, moved: MovedSheet) {
        if !moved.left_old_path && moved.is_dirty == moved.was_dirty {
            return;
        }
        if moved.is_dirty {
            self.mark_document_dirty(to);
        } else {
            self.mark_document_clean(to);
        }
    }

    /// The document at `from` goes on in a copy: what is recorded of its old
    /// file, a refused save included, goes. Only then: a document that stays
    /// is still compared with the version it knows (#4572).
    fn leaves_file(&mut self, from: &Path) {
        self.document_saves.forget_disk_records(from);
        self.document_saves.clear_failure(from);
    }

    /// Whether the sheet of `from` went on in its copy at `to`.
    pub(crate) fn sheet_left_for_copy(&self, from: &Path, to: &Path) -> bool {
        self.engines.contains_key(to) && !self.engines.contains_key(from)
    }

    /// The copy of the board at `from`, as it was at `revision`, is written
    /// at `to`. `None` when nothing follows it: the board was closed, or
    /// another was opened there meanwhile.
    pub(crate) fn board_copy_written(
        &mut self,
        from: &Path,
        to: &Path,
        revision: u64,
    ) -> Option<BoardCopied> {
        if !self.holds_pcb(from) || self.pcb_path_clash(from, to) {
            return None;
        }
        // Glyphs worked out since (#4383) are derived data: the copy still
        // holds what the board holds.
        let holds_all = self.board_holds_content_of(from, revision);
        // The records of the old file go before the board moves, so that they
        // do not replace those the write just made for the new one.
        self.leaves_file(from);
        Some(BoardCopied { holds_all })
    }
}

#[cfg(test)]
#[path = "save_as_landing_tests.rs"]
mod tests;
