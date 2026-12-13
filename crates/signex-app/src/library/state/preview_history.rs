//! Undo / redo of a Component Preview's row, with a saved position (#1854).
//!
//! The row's edits form a line of whole-row snapshots. The depth the line
//! held when the row last equalled its stored copy is a [`SavePoint`], so
//! undoing every edit since the save reads clean again and a redo reads
//! dirty again. A point that no step can reproduce any more is forgotten and
//! the row stays dirty until the next save: when in doubt, dirty.

use std::sync::Arc;

use signex_engine::{
    AppliedStep, RevisionDropped, RevisionPoint, Stamped, StepMark, StepProvenance,
    revision_point_of,
};
use signex_history::History;
use signex_library::ComponentRow;

use super::preview::PinMapInlineState;
use super::{RowDraft, RowEditor, RowEditorMut};

/// Depth cap of the undo and redo stacks.
const HISTORY_DEPTH: usize = signex_history::DEFAULT_UNDO_DEPTH;

/// The snapshot history and saved position of one preview's row; each step
/// carries who made it (#3067). The second field is the revision the row
/// last changed at without a step (#3931): when the history was opened,
/// restarted or rebased.
#[derive(Debug)]
pub struct RowHistory(History<Stamped<ComponentRow>>, u64);

impl RowHistory {
    /// A row read from the library: the empty history is the saved state.
    pub fn at_start() -> Self {
        Self(
            History::at_start(HISTORY_DEPTH),
            signex_engine::next_revision(),
        )
    }

    /// The revision the row last changed at without leaving a step: the
    /// history opened, restarted or took a cascade (#3931).
    pub fn changed_at(&self) -> u64 {
        self.1
    }

    /// Keep `depth` undo steps from now on; lowering it drops the oldest.
    pub fn set_undo_depth(&mut self, depth: usize) {
        self.0.set_cap(depth);
    }

    /// How many undo steps are kept.
    pub fn undo_depth(&self) -> usize {
        self.0.cap()
    }

    /// Is the row away from the state the library stores (or is that state
    /// unknown)?
    pub fn is_dirty(&self) -> bool {
        self.0.is_dirty()
    }

    /// Every row an undo or redo can restore.
    pub fn rows(&self) -> impl Iterator<Item = &ComponentRow> {
        self.0.states().map(|step| &step.state)
    }

    /// Is there an edit to undo?
    pub fn can_undo(&self) -> bool {
        self.0.can_undo()
    }

    /// Is there an undone edit to redo?
    pub fn can_redo(&self) -> bool {
        self.0.can_redo()
    }

    /// Carry a cascade's pins and version into every state an undo or redo
    /// can restore, so stepping to one does not bring back a pre-cascade pin
    /// (#1840).
    pub fn rebase_onto_cascade(&mut self, stored: &ComponentRow) {
        for step in self.0.states_mut() {
            crate::library::preview_rebase::rebase_onto_cascade(&mut step.state, stored);
        }
        self.1 = signex_engine::next_revision();
    }

    /// The current row is what a save is writing.
    pub fn mark_saved(&mut self) {
        self.0.mark_saved();
    }

    /// No state reproduces the stored copy: dirty until the next save.
    pub fn forget(&mut self) {
        self.0.forget();
    }

    /// Drop every step and forget the saved position: the row changed in a
    /// way a snapshot cannot undo (a bound primitive).
    pub fn drop_steps_stay_dirty(&mut self) {
        self.restart(false);
    }

    /// Drop every step; the current row is the saved state when `saved`.
    pub fn restart(&mut self, saved: bool) {
        self.0.restart(saved);
        self.1 = signex_engine::next_revision();
    }

    /// An edit turned `before` into the current row.
    fn record(&mut self, before: ComponentRow) {
        self.0.record(Stamped::recorded_now(before));
    }

    /// The row as it was at `revision` (#3894): `None` when it still is.
    fn state_at(&self, revision: u64) -> Result<Option<ComponentRow>, RevisionDropped> {
        let trimmed = self.0.position() > self.0.undo_len();
        let steps = self.0.undo_steps();
        Ok(match revision_point_of(steps, trimmed, revision)? {
            RevisionPoint::Now => None,
            RevisionPoint::Before(at) => Some(steps[at].state.clone()),
        })
    }

    /// Move one step: the state to show, the `current` one going to the
    /// opposite stack with the step's stamp.
    fn step(&mut self, current: ComponentRow, undo: bool) -> Option<ComponentRow> {
        let target = self.0.begin_step(undo)?;
        let stamp = target.stamp.carried_now(undo);
        self.0.finish_step(Stamped::new(current, stamp), undo);
        Some(target.state)
    }

    /// Give `provenance` to every step recorded after `mark` that has none
    /// yet. Returns how many took it.
    pub fn stamp_steps_after(&mut self, mark: StepMark, provenance: &Arc<StepProvenance>) -> usize {
        signex_engine::stamp_history_after(&mut self.0, mark, provenance)
    }

    /// The applied steps whose last application left a revision after
    /// `since`, oldest first, each with the row's fields it changed (by their
    /// stored name). `row` is the row as it is now.
    pub fn applied_steps_since(&self, row: &ComponentRow, since: u64) -> Vec<AppliedStep> {
        signex_engine::applied_steps(&self.0, since, |step, next| {
            let after = next.map_or(row, |next| &next.state);
            signex_engine::field_changes("field", &step.state, after)
        })
    }
}

/// What an inline edit started from, taken by
/// [`RowDraft::begin_edit`].
pub struct EditScope {
    before: ComponentRow,
    marks: u64,
}

impl RowDraft {
    /// Capture the row before an inline edit; settle it with
    /// [`Self::finish_edit`].
    pub fn begin_edit(&self) -> EditScope {
        EditScope {
            before: self.row.clone(),
            marks: self.dirty_marks,
        }
    }

    /// Record what an inline edit did. An edit that changed the row is one
    /// undo step; one that dirtied the preview without changing the row (the
    /// simulation model, which the row snapshots do not hold) or re-bound a
    /// primitive (whose resolved copy a snapshot does not hold) leaves no
    /// step that reproduces the stored copy, so the preview stays dirty
    /// until saved.
    pub fn finish_edit(&mut self, scope: EditScope) {
        if self.dirty_marks == scope.marks {
            return;
        }
        let before = scope.before;
        if self.row == before {
            self.history.forget();
        } else if self.row.symbol_ref != before.symbol_ref
            || self.row.footprint_ref != before.footprint_ref
            || self.row.sim_ref != before.sim_ref
        {
            self.history.drop_steps_stay_dirty();
        } else {
            self.history.record(before);
        }
        self.dirty = true;
        // A replaced pick is spent unless the row, the copy being saved or an
        // undo / redo step pins it.
        self.prune_staged_datasheets();
    }

    /// The row changed outside an inline edit and no snapshot can undo it
    /// (a primitive bound in the library): start a new history, still dirty
    /// exactly when the row was.
    pub fn restart_history(&mut self) {
        let saved = !self.dirty && !self.history.is_dirty();
        self.history.restart(saved);
        // The steps that pinned a PDF are gone.
        self.prune_staged_datasheets();
    }

    /// The row is being written: its current state is the saved position.
    pub fn begin_save(&mut self) {
        self.saving_row = Some(self.row.clone());
        self.history.mark_saved();
    }

    /// The save did not reach the library: the position it named never
    /// reached disk.
    pub fn abort_save(&mut self) {
        self.saving_row = None;
        self.history.forget();
    }

    /// The flag after the history moved: dirty away from the saved position,
    /// and a dirty row stays dirty while its save is in flight.
    pub fn sync_dirty(&mut self) {
        self.dirty = self.history.is_dirty() || (self.saving_row.is_some() && self.dirty);
    }

    /// Rebase the row and every history state onto the row a cascade
    /// rewrote (#1840).
    pub fn rebase_onto_cascade(&mut self, stored: &ComponentRow) {
        crate::library::preview_rebase::rebase_onto_cascade(&mut self.row, stored);
        self.history.rebase_onto_cascade(stored);
    }
}

impl RowEditor<'_> {
    /// Whether Undo has something to do: an edit, or half-typed text to drop.
    pub fn can_undo_step(&self) -> bool {
        self.draft.history.can_undo() || !self.gui.params_edit_buf.is_empty()
    }

    /// Whether Redo has something to do: never with half-typed text.
    pub fn can_redo_step(&self) -> bool {
        self.draft.history.can_redo() && self.gui.params_edit_buf.is_empty()
    }
}

impl RowEditorMut<'_> {
    fn clear_edit_buffers(&mut self) {
        let gui = &mut *self.gui;
        gui.params_edit_buf.clear();
        gui.params_prefix.clear();
        gui.params_slot.clear();
        gui.params_error.clear();
        gui.params_note.clear();
        gui.pin_map_state = PinMapInlineState::default();
    }

    /// Undo or redo one edit. `false` when there is nothing to step to.
    /// Versions, pins and the base revision stay the current row's: only the
    /// edits move.
    pub fn step_history(&mut self, undo: bool) -> bool {
        // Half-typed text is not an edit yet: an undo only drops it, and a
        // redo (which re-applies an undone step) leaves it alone.
        if !self.gui.params_edit_buf.is_empty() {
            if !undo {
                return false;
            }
            self.clear_edit_buffers();
            self.draft.note_edit();
            return true;
        }
        let draft = &mut *self.draft;
        let Some(mut target) = draft.history.step(draft.row.clone(), undo) else {
            return false;
        };
        crate::library::preview_rebase::rebase_onto_cascade(&mut target, &draft.row);
        draft.row = target;
        // The buffers hold state set against the row that was just replaced.
        // `params_edit_buf` is empty here (the branch above returned), so what
        // this clears is the rest: a picked SI prefix and slot with no typed
        // number (a later commit would scale by that prefix), the field
        // errors and notes, and an open pin-map override edit (its Save
        // would apply the buffered pad to the stepped row). Pinned by
        // `a_step_closes_an_open_override_edit_and_forgets_a_picked_prefix`.
        self.clear_edit_buffers();
        self.draft.note_edit();
        self.draft.sync_dirty();
        true
    }

    /// Put the row back to the state it held at `revision` (#3894), as one
    /// undo step: as on a step, versions, pins and the base revision stay
    /// the current row's. `Ok(false)` when it still holds it. Half-typed
    /// text is the caller's to refuse first: this drops it.
    pub fn restore_revision(&mut self, revision: u64) -> Result<bool, RevisionDropped> {
        let Some(mut target) = self.draft.history.state_at(revision)? else {
            return Ok(false);
        };
        crate::library::preview_rebase::rebase_onto_cascade(&mut target, &self.draft.row);
        if target == self.draft.row {
            return Ok(false);
        }
        let before = std::mem::replace(&mut self.draft.row, target);
        self.draft.history.record(before);
        // The buffers hold state set against the row that was replaced.
        self.clear_edit_buffers();
        self.draft.note_edit();
        self.draft.sync_dirty();
        self.draft.prune_staged_datasheets();
        Ok(true)
    }
}

#[cfg(test)]
mod tests {

    use signex_library::LifecycleState;

    use super::*;
    use crate::library::component_preview::apply_inline_edit;
    use crate::library::component_preview::test_row;
    use crate::library::messages::EditorMsg;
    use crate::library::state::ComponentPreviewState;

    fn preview() -> ComponentPreviewState {
        ComponentPreviewState::from_row(test_row())
    }

    fn set_state(state: &mut ComponentPreviewState, lifecycle: LifecycleState) {
        apply_inline_edit(&mut state.editor_mut(), EditorMsg::SetLifecycle(lifecycle));
    }

    #[test]
    fn undo_to_the_opened_row_reads_clean_and_redo_dirty() {
        let mut state = preview();
        set_state(&mut state, LifecycleState::Released);
        assert!(state.draft.dirty);
        assert!(state.editor_mut().step_history(true));
        assert!(
            !state.draft.dirty && !state.editor().has_unsaved_edits(),
            "back at the file"
        );
        assert!(state.editor_mut().step_history(false));
        assert!(state.draft.dirty, "redo leaves the file again");
    }

    #[test]
    fn undo_restores_the_edit_and_keeps_the_base_revision() {
        let mut state = preview();
        let before = state.draft.row.state;
        state.draft.row.server_revision = Some(3);
        set_state(&mut state, LifecycleState::Deprecated);
        state.draft.row.server_revision = Some(9);
        assert!(state.editor_mut().step_history(true));
        assert_eq!(state.draft.row.state, before);
        assert_eq!(state.draft.row.server_revision, Some(9));
    }

    #[test]
    fn saved_position_is_where_the_save_snapshot_was_taken() {
        let mut state = preview();
        set_state(&mut state, LifecycleState::Released);
        state.draft.begin_save();
        state.draft.saving_row = None; // the write landed
        state.draft.sync_dirty();
        assert!(!state.draft.dirty);
        set_state(&mut state, LifecycleState::Deprecated);
        assert!(state.draft.dirty);
        assert!(state.editor_mut().step_history(true));
        assert!(!state.draft.dirty, "undo returns to what was saved");
        assert!(state.editor_mut().step_history(true));
        assert!(state.draft.dirty, "undoing past the save leaves the file");
    }

    #[test]
    fn a_dirty_row_stays_dirty_while_its_save_is_in_flight() {
        let mut state = preview();
        set_state(&mut state, LifecycleState::Released);
        state.draft.begin_save();
        assert!(state.editor_mut().step_history(true));
        assert!(state.editor_mut().step_history(false));
        assert!(state.draft.dirty, "the write has not landed");
    }

    #[test]
    fn a_failed_save_forgets_the_position() {
        let mut state = preview();
        set_state(&mut state, LifecycleState::Released);
        state.draft.begin_save();
        state.draft.abort_save();
        set_state(&mut state, LifecycleState::Deprecated);
        assert!(state.editor_mut().step_history(true));
        assert!(state.draft.dirty, "that state never reached the file");
    }

    #[test]
    fn a_dirtying_edit_that_leaves_the_row_alone_cannot_be_undone_clean() {
        let mut state = preview();
        set_state(&mut state, LifecycleState::Released);
        let scope = state.draft.begin_edit();
        state.draft.mark_dirty(); // e.g. the simulation model, not in the row
        state.draft.finish_edit(scope);
        assert!(state.editor_mut().step_history(true));
        assert!(state.draft.dirty);
    }

    #[test]
    fn a_half_typed_value_still_counts_as_unsaved_at_the_saved_position() {
        let mut state = preview();
        state.gui.params_edit_buf.insert("v".into(), "1.".into());
        assert!(!state.draft.dirty && state.editor().has_unsaved_edits());
    }

    #[test]
    fn an_edit_after_undoing_below_the_saved_position_forgets_it() {
        let mut state = preview();
        set_state(&mut state, LifecycleState::Released);
        state.draft.begin_save();
        state.draft.saving_row = None;
        assert!(state.editor_mut().step_history(true));
        set_state(&mut state, LifecycleState::Deprecated);
        assert!(state.editor_mut().step_history(true));
        assert!(
            state.draft.dirty,
            "the saved state is gone from the history"
        );
    }

    #[test]
    fn the_opened_step_evicted_at_the_depth_cap_stays_dirty() {
        let mut state = preview();
        for i in 0..=HISTORY_DEPTH {
            let next = if i % 2 == 0 {
                LifecycleState::Released
            } else {
                LifecycleState::Deprecated
            };
            set_state(&mut state, next);
        }
        for _ in 0..HISTORY_DEPTH {
            assert!(state.editor_mut().step_history(true));
        }
        assert!(state.draft.dirty, "the opened state fell off the stack");
    }

    #[test]
    fn undo_after_a_cascade_keeps_the_cascade_pin_of_a_restored_alternate() {
        use signex_library::{AlternateSymbol, PrimitiveRef};
        let mut row = crate::library::component_preview::test_row();
        let alt = PrimitiveRef::new(uuid::Uuid::now_v7(), uuid::Uuid::now_v7());
        row.alternate_symbols
            .push(AlternateSymbol::new(alt, "", "IEC"));
        row.alternate_symbols[0].symbol_version = "0.0.1".into();
        let mut state = ComponentPreviewState::from_row(row.clone());
        apply_inline_edit(
            &mut state.editor_mut(),
            EditorMsg::AlternateSymbolRemoved { idx: 0 },
        );
        let mut stored = row;
        stored.alternate_symbols[0].symbol_version = "0.0.2".into();
        stored.server_revision = Some(9);
        state.draft.rebase_onto_cascade(&stored); // what Rebased does
        assert!(state.editor_mut().step_history(true));
        assert_eq!(state.draft.row.alternate_symbols[0].symbol_version, "0.0.2");
    }

    #[test]
    fn the_first_undo_with_a_half_typed_value_only_drops_the_text() {
        let mut state = preview();
        set_state(&mut state, LifecycleState::Released);
        state.gui.params_edit_buf.insert("v".into(), "1.".into());
        assert!(state.editor_mut().step_history(true));
        assert!(state.gui.params_edit_buf.is_empty());
        assert_eq!(
            state.draft.row.state,
            LifecycleState::Released,
            "no step yet"
        );
        assert!(state.editor_mut().step_history(true));
        assert!(!state.draft.dirty);
    }

    #[test]
    fn a_redo_with_a_half_typed_value_does_nothing_and_keeps_the_text() {
        let mut state = preview();
        set_state(&mut state, LifecycleState::Released);
        assert!(state.editor_mut().step_history(true));
        state.gui.params_edit_buf.insert("v".into(), "1.".into());
        assert!(!state.editor().can_redo_step());
        assert!(!state.editor_mut().step_history(false));
        assert_eq!(state.gui.params_edit_buf.len(), 1, "the text stays");
        assert!(
            state.draft.history.can_redo(),
            "the undone step is still there"
        );
    }

    /// #3288: the clear after a step, with no typed number pending (so the
    /// half-typed branch does not run). An open pin-map override edit and a
    /// picked prefix are state set against the replaced row: the step drops
    /// both, so neither reaches the stepped row.
    #[test]
    fn a_step_closes_an_open_override_edit_and_forgets_a_picked_prefix() {
        use signex_library::ParamValue;
        use signex_types::quantity::SiPrefix;

        let mut state = preview();
        set_state(&mut state, LifecycleState::Released);
        // An override edit opened and typed into, not saved.
        apply_inline_edit(
            &mut state.editor_mut(),
            EditorMsg::PinMapOpenOverrideEdit("1".into()),
        );
        apply_inline_edit(
            &mut state.editor_mut(),
            EditorMsg::PinMapOverrideBufChanged {
                pin: "1".into(),
                value: "7".into(),
            },
        );
        // A prefix picked for a parameter with no stored value and nothing
        // typed: it is remembered, with no number to commit yet.
        apply_inline_edit(
            &mut state.editor_mut(),
            EditorMsg::ParamPrefixPicked {
                name: "r".into(),
                unit: "ohm".into(),
                prefix: SiPrefix::Kilo,
                slot: None,
            },
        );
        assert!(state.gui.params_edit_buf.is_empty(), "nothing typed");
        assert_eq!(state.gui.params_prefix.get("r"), Some(&SiPrefix::Kilo));
        assert_eq!(state.gui.pin_map_state.override_buf, "7");

        assert!(state.editor_mut().step_history(true));
        assert_eq!(state.gui.pin_map_state, PinMapInlineState::default());
        assert!(state.gui.params_prefix.is_empty());
        assert!(state.gui.params_slot.is_empty());

        // What the override editor's Save would send, if it were still open.
        if let Some(pin) = state.gui.pin_map_state.expanded_row.clone() {
            let pad = state.gui.pin_map_state.override_buf.clone();
            apply_inline_edit(
                &mut state.editor_mut(),
                EditorMsg::PinMapAddOverride { pin, pad },
            );
        }
        assert!(state.draft.row.pin_map_overrides.is_empty());

        // A number typed afterwards commits in no prefix, not the old pick.
        apply_inline_edit(
            &mut state.editor_mut(),
            EditorMsg::ParamSetMeasurementBuf {
                name: "r".into(),
                buf: "4.7".into(),
                slot: None,
            },
        );
        apply_inline_edit(
            &mut state.editor_mut(),
            EditorMsg::ParamCommitMeasurement {
                name: "r".into(),
                unit: "ohm".into(),
            },
        );
        match state.draft.row.parameters.get("r") {
            Some(ParamValue::Measurement { value, .. }) => {
                assert!((value - 4.7).abs() < 1e-9, "stored {value}, not 4.7 kΩ");
            }
            other => panic!("expected a measurement, got {other:?}"),
        }
    }
}
