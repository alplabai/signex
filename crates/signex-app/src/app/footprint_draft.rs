//! The core-bound half of a `.snxfpt` editor (ADR-0006, "Before 4a"): the
//! content, its history and its save bookkeeping. The GUI half is
//! `FootprintEditorView`; both live in `FootprintDocument`, which keeps Undo
//! and Redo because a step also gives back the view's selection. Nothing here
//! may name an iced or canvas type (`scripts/check_uifree_state.sh`).
//!
//! The authoritative pad list is `content.pads` (#3314), so `file` can be
//! stale until `sync_pads_to_primitive` runs (before every save and
//! autosave).

use signex_library::{Footprint, FootprintFile};

use super::footprint_history::{FieldEditKey, FootprintHistorySnapshot};
use super::footprint_pad::FootprintContent;

#[derive(Debug)]
pub struct FootprintDraft {
    /// Multi-footprint container backing this `.snxfpt` tab. The editor
    /// works against `file.footprints[active_idx]`; access via
    /// [`primitive`](Self::primitive) / [`primitive_mut`](Self::primitive_mut).
    pub file: FootprintFile,
    /// The container as this editor last loaded or saved it; see
    /// [`SymbolDraft::baseline`](super::SymbolDraft::baseline) (#902). Taken
    /// before the load repairs are cleared, so a repaired footprint counts as
    /// changed.
    pub baseline: FootprintFile,
    /// Which footprint within the file is currently being edited. The
    /// Footprint Library left-dock panel and the canvas tab strip drive this;
    /// defaults to the first footprint.
    pub active_idx: usize,
    /// The active footprint's pads and sketch solve state (#3314).
    pub content: FootprintContent,
    /// Unsaved edits in this draft. Private: edits call [`Self::mark_dirty`];
    /// the workspace reads and clears it through `DocumentState`.
    dirty: bool,
    /// The stamp of the last container save started from this editor
    /// (`DocumentSaves::mint_generation`); `0` until one starts.
    pub save_generation: u64,
    /// Primitives of this container whose component rows a failed cascade
    /// left behind and a retry can still move; the next Save cascades them
    /// even with no new edit.
    pub cascade_owed: Vec<uuid::Uuid>,
    /// Undo / redo snapshots, capped at `FootprintDocument::HISTORY_DEPTH`,
    /// and the depth at which this draft last equalled its file, so Undo back
    /// to it reads clean (#1854). Pre-mutation snapshots are recorded ahead
    /// of each dispatcher mutation; a new one clears redo.
    pub history: signex_history::History<FootprintHistorySnapshot>,
    /// The field the last `FootprintDocument::record_edit` changed, tagged
    /// with the footprint it belonged to: a field key names a pad index or a
    /// sketch id, which only identify something within one footprint of a
    /// multi-footprint file. A text input fires one message per keystroke;
    /// while the same field keeps being edited, those edits share the one
    /// snapshot taken before the first of them, so typing a description is
    /// one undo step and does not push earlier edits out of the depth-capped
    /// history. Cleared by every other history push, undo and redo, and by a
    /// sibling switch, add or delete (anything that rewrites `active_idx`).
    pub(in crate::app) last_edit_key: Option<(FieldEditKey, usize)>,
    /// The id the last history step was given; see
    /// [`FootprintHistorySnapshot::step_id`].
    last_step_id: u64,
}

impl FootprintDraft {
    /// A draft of `file` on its first footprint, whose pads and solve state
    /// are `content`. `repaired` says the load repaired it, so it differs
    /// from the disk: dirty, with no clean depth.
    pub fn new(
        file: FootprintFile,
        baseline: FootprintFile,
        content: FootprintContent,
        repaired: bool,
        history_depth: usize,
    ) -> Self {
        Self {
            file,
            baseline,
            active_idx: 0,
            content,
            // An arc repaired on load differs from what is on disk, so the
            // document opens dirty and a save persists the repair.
            dirty: repaired,
            save_generation: 0,
            cascade_owed: Vec::new(),
            history: if repaired {
                signex_history::History::unknown(history_depth)
            } else {
                signex_history::History::at_start(history_depth)
            },
            last_edit_key: None,
            last_step_id: 0,
        }
    }

    /// Does this draft hold edits that are not on disk?
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// An edit changed the draft. A change at the saved depth that no
    /// undo step records leaves no step that reproduces the file, so the
    /// save point is forgotten; a recorded edit has already moved the depth
    /// (or restores the point from its snapshot, see [`Self::commit_history`]).
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
        self.history.forget_if_current();
    }

    /// Set the flag outright: a save or discard clears it.
    pub fn set_dirty(&mut self, dirty: bool) {
        self.dirty = dirty;
    }

    /// A save is writing the current content: it is the state Undo and Redo
    /// return to as clean, and the flag clears until the next edit.
    pub fn mark_saved(&mut self) {
        self.history.mark_saved();
        self.dirty = false;
    }

    /// An edit was rejected and the document is as `snap` captured it: give
    /// back the save point and the flag the edit's `mark_dirty` disturbed.
    pub(crate) fn give_back_rejected_edit(&mut self, point: super::SavePoint, dirty_before: bool) {
        self.history.set_point(point);
        self.dirty = dirty_before || !self.cascade_owed.is_empty();
    }

    /// Dirty exactly when the history is away from the saved depth (or rows
    /// are still owed): the flag after an Undo or Redo.
    pub(in crate::app) fn sync_dirty_to_history(&mut self) {
        self.dirty = self.history.is_dirty() || !self.cascade_owed.is_empty();
    }

    /// Record `snap` as an undo step: clears redo and evicts the oldest step
    /// at the history depth. Not called for a rejected edit, so a rejection
    /// leaves history and redo exactly as they were.
    pub(crate) fn commit_history(
        &mut self,
        snap: FootprintHistorySnapshot,
    ) -> Option<FootprintHistorySnapshot> {
        self.history.set_point(snap.point);
        let evicted = self.history.record(snap);
        self.last_edit_key = None;
        evicted
    }

    /// The id for the next history step.
    pub(in crate::app) fn next_step_id(&mut self) -> u64 {
        self.last_step_id += 1;
        self.last_step_id
    }

    /// Borrow the footprint currently being edited. Falls back to
    /// the first footprint when `active_idx` is out of range
    /// (defensive — should never happen in practice). Panics only
    /// when the file has zero footprints, which the loader rejects.
    pub fn primitive(&self) -> &Footprint {
        let idx = self
            .active_idx
            .min(self.file.footprints.len().saturating_sub(1));
        &self.file.footprints[idx]
    }

    /// Mutable borrow of the active footprint — used by canvas
    /// mutations (add/move/delete pad etc.). Same out-of-range
    /// fallback as [`primitive`](Self::primitive).
    pub fn primitive_mut(&mut self) -> &mut Footprint {
        let idx = self
            .active_idx
            .min(self.file.footprints.len().saturating_sub(1));
        &mut self.file.footprints[idx]
    }

    /// [`Self::primitive_mut`] beside the content, borrowed disjointly.
    pub fn content_and_primitive_mut(&mut self) -> (&mut FootprintContent, &mut Footprint) {
        let idx = self
            .active_idx
            .min(self.file.footprints.len().saturating_sub(1));
        (&mut self.content, &mut self.file.footprints[idx])
    }
}
