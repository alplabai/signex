//! Undo / redo snapshots for the Symbol editor.
//!
//! A step captures the whole `.snxsym` container plus the active index,
//! not just the active symbol: an edit of symbol A, a switch to B and an
//! undo must put A's edit back into A, and deleting a symbol must be
//! undoable (#760). Mirrors `FootprintHistorySnapshot`.
//!
//! The symbols are held as `Arc<Symbol>` and a new snapshot reuses the
//! `Arc` of every symbol that equals its counterpart in a neighbouring
//! step, so an edit costs one cloned symbol, not a clone of the file.

use std::collections::HashMap;
use std::sync::Arc;

use signex_library::{Symbol, SymbolFile};
use uuid::Uuid;

use super::SavePoint;
use super::SymbolDraft;
use super::documents::{FieldEditKey, SymbolDocument};
use crate::library::editor::symbol::SymbolSelectionRecord;

/// One undo / redo step: the container and which symbol was active.
#[derive(Debug, Clone)]
pub struct SymbolHistorySnapshot {
    /// The container with its symbol list emptied; see [`Self::symbols`].
    header: SymbolFile,
    /// The file's symbols, structurally shared with neighbouring steps.
    pub symbols: Vec<Arc<Symbol>>,
    pub active_idx: usize,
    /// The save point when the step was captured; see
    /// [`SymbolDocument::commit_history`].
    point: SavePoint,
    /// Who made the step and the revision it left (#3067): given when the
    /// step is recorded, carried across undo and redo.
    pub(in crate::app) stamp: signex_engine::StepStamp,
}

impl SymbolHistorySnapshot {
    /// The step's symbol equal to `symbol`, looked up at `idx` first
    /// (the common case) and by uuid when a delete shifted the slots.
    fn shared_copy_of(&self, idx: usize, symbol: &Symbol) -> Option<&Arc<Symbol>> {
        let at = |candidate: &&Arc<Symbol>| ***candidate == *symbol;
        self.symbols.get(idx).filter(at).or_else(|| {
            self.symbols
                .iter()
                .filter(|s| s.uuid == symbol.uuid)
                .find(at)
        })
    }
}

impl SymbolDraft {
    /// Capture the current container and active index. Symbols equal to
    /// ones in the newest undo / redo step share that step's allocation.
    pub fn snapshot(&self) -> SymbolHistorySnapshot {
        let neighbours = [
            self.history.undo_steps().last(),
            self.history.redo_steps().last(),
        ];
        let symbols = self
            .file
            .symbols
            .iter()
            .enumerate()
            .map(|(idx, symbol)| {
                neighbours
                    .iter()
                    .flatten()
                    .find_map(|step| step.shared_copy_of(idx, symbol))
                    .map_or_else(|| Arc::new(symbol.clone()), Arc::clone)
            })
            .collect();
        SymbolHistorySnapshot {
            header: SymbolFile {
                format: self.file.format.clone(),
                file_uuid: self.file.file_uuid,
                display_name: self.file.display_name.clone(),
                copied_from: self.file.copied_from,
                symbols: Vec::new(),
                created: self.file.created,
                updated: self.file.updated,
            },
            symbols,
            active_idx: self.active_idx,
            point: self.history.point(),
            stamp: signex_engine::StepStamp::default(),
        }
    }

    /// Write a snapshot's content back. The file's id is the live one: a
    /// step brings back content, not identity (#2172).
    fn restore(&mut self, snap: SymbolHistorySnapshot) {
        let live_id = self.file.file_uuid;
        self.file = SymbolFile {
            symbols: snap.symbols.into_iter().map(Arc::unwrap_or_clone).collect(),
            file_uuid: live_id,
            ..snap.header
        };
        self.active_idx = snap
            .active_idx
            .min(self.file.symbols.len().saturating_sub(1));
        self.last_edit_key = None;
    }

    /// Dirty exactly when the history is away from the saved depth (or rows
    /// are still owed): the flag after an Undo or Redo (#1854).
    fn sync_dirty_to_history(&mut self) {
        self.set_dirty(self.history.is_dirty() || !self.cascade_owed.is_empty());
        self.note_change();
    }

    /// Record `snap` as an undo step: clears redo, evicts the oldest step
    /// past the depth cap and ends any coalescing run. The save
    /// point is the one `snap` captured, so an edit's own `mark_dirty`
    /// between the capture and this call cannot cost it; a point on the
    /// cleared redo branch or on the evicted step is forgotten.
    pub fn commit_history(&mut self, mut snap: SymbolHistorySnapshot) {
        snap.stamp = signex_engine::StepStamp::recorded_now();
        self.history.set_point(snap.point);
        self.history.record(snap);
        self.last_edit_key = None;
        self.history_generation += 1;
    }

    /// A save bumped `versions`, by symbol uuid (#832): the file and every
    /// state an undo or redo can restore take them, so no step brings back
    /// a version the library has moved past, and the revision moves
    /// (#3935). Steps that shared a symbol still share its rebased copy.
    pub(crate) fn take_saved_versions(&mut self, versions: &HashMap<Uuid, String>) {
        if versions.is_empty() {
            return;
        }
        apply_symbol_versions(&mut self.file, versions);
        // (old copy, rebased copy): the old one is held so its address
        // cannot be reused while the loop runs.
        let mut rebased: Vec<(Arc<Symbol>, Arc<Symbol>)> = Vec::new();
        for step in self.history.states_mut() {
            for shared in &mut step.symbols {
                let Some(version) = versions.get(&shared.uuid) else {
                    continue;
                };
                if shared.version == *version {
                    continue;
                }
                let found = (rebased.iter())
                    .find(|(old, _)| Arc::ptr_eq(old, shared))
                    .map(|(_, copy)| Arc::clone(copy));
                let copy = found.unwrap_or_else(|| {
                    let mut symbol = (**shared).clone();
                    symbol.version.clone_from(version);
                    let copy = Arc::new(symbol);
                    rebased.push((Arc::clone(shared), Arc::clone(&copy)));
                    copy
                });
                *shared = copy;
            }
        }
        self.note_change();
    }

    /// Apply one Undo (`back`) or Redo step to the content. Returns the
    /// symbol index active before it, or `None` when there is no step.
    fn step(&mut self, back: bool) -> Option<usize> {
        let snap = self.history.begin_step(back)?;
        self.end_move_run();
        let mut current = self.snapshot();
        current.stamp = snap.stamp.carried_now(back);
        self.history.finish_step(current, back);
        self.history_generation += 1;
        let previous_idx = self.active_idx;
        self.restore(snap);
        self.sync_dirty_to_history();
        Some(previous_idx)
    }
}

/// Carry the versions a save bumped, by symbol uuid, into `file`.
pub(in crate::app) fn apply_symbol_versions(
    file: &mut SymbolFile,
    versions: &HashMap<Uuid, String>,
) {
    for symbol in &mut file.symbols {
        if let Some(version) = versions.get(&symbol.uuid) {
            symbol.version.clone_from(version);
        }
    }
}

impl SymbolDocument {
    /// Depth cap for the undo / redo stacks.
    pub const HISTORY_DEPTH: usize = signex_history::DEFAULT_UNDO_DEPTH;

    /// See [`SymbolDraft::snapshot`].
    pub fn snapshot(&self) -> SymbolHistorySnapshot {
        self.draft.snapshot()
    }

    /// See [`SymbolDraft::commit_history`]. The selection is recorded with
    /// the step, against the snapshot's content, so Undo can bring it back
    /// (#3207); the record stays in the GUI view, never in the draft.
    pub fn commit_history(&mut self, snap: SymbolHistorySnapshot) {
        let record = SymbolSelectionRecord::capture(
            self.gui.selected.as_ref(),
            snap.symbols.get(snap.active_idx).map(Arc::as_ref),
        );
        let undo_before = self.draft.history.undo_len();
        self.draft.commit_history(snap);
        let undo_after = self.draft.history.undo_len();
        self.gui
            .selection_history
            .recorded(record, undo_before, undo_after);
    }

    /// Start the newly active symbol on unit 1 with a fresh viewport, so
    /// it does not inherit the previous symbol's unit, pan or zoom.
    pub(crate) fn reset_view_for_symbol_switch(&mut self) {
        self.gui.selected = None;
        self.draft.active_part = 1;
        self.draft.active_body = signex_types::schematic::BodyStyle::Normal;
        self.reset_camera_origin_center();
        self.gui.cursor_mm = None;
        self.gui.canvas_cache.clear();
    }

    /// Run a Properties-panel edit as one undo step. `edit` returns
    /// whether it changed anything; the step is only recorded then, so a
    /// rejected edit (missing target) leaves history and redo untouched.
    /// With a `key`, repeated edits of the same field of the same symbol
    /// share the first one's step, so typing in a text input is one step.
    /// Mirrors `FootprintDocument::record_edit`.
    pub fn record_edit(
        &mut self,
        key: Option<FieldEditKey>,
        edit: impl FnOnce(&mut Self) -> bool,
    ) -> bool {
        let key = key.map(|field| (field, self.draft.active_idx));
        let coalesce = key.is_some() && self.draft.last_edit_key == key;
        let snap = (!coalesce).then(|| self.snapshot());
        if !edit(self) {
            return false;
        }
        if let Some(snap) = snap {
            self.commit_history(snap);
        } else {
            self.draft.history_generation += 1;
            // The run's step now leaves the file where this keystroke did.
            if let Some(step) = self.draft.history.undo_steps_mut().last_mut() {
                step.stamp.moved_now();
            }
        }
        self.draft.last_edit_key = key;
        true
    }

    /// Step back. Returns whether a step was applied.
    pub fn undo(&mut self) -> bool {
        self.apply_history_step(true)
    }

    /// Step forward. Returns whether a step was applied.
    pub fn redo(&mut self) -> bool {
        self.apply_history_step(false)
    }

    /// The drag lives outside the snapshot and a step closes it (in
    /// [`SymbolDraft::step`]). The selection comes back as it was when the
    /// step was recorded, less the items gone from the restored content
    /// (#3207). A step that lands on a different symbol resets the unit and
    /// viewport as a symbol switch does, so new pins cannot land on a unit
    /// the symbol lacks.
    fn apply_history_step(&mut self, back: bool) -> bool {
        let history = &self.draft.history;
        let before = (history.undo_len(), history.redo_len());
        let selected = self.gui.selected.as_ref();
        let current = SymbolSelectionRecord::capture(selected, Some(self.primitive()));
        let Some(previous_idx) = self.draft.step(back) else {
            return false;
        };
        let history = &self.draft.history;
        let after = (history.undo_len(), history.redo_len());
        let shown = self
            .gui
            .selection_history
            .stepped(back, current, before, after);
        self.settle_unit_after_step(previous_idx);
        self.gui.selected = shown.and_then(|record| record.resolve(self.primitive()));
        true
    }

    /// After a step that showed `previous_idx`: the same symbol keeps its
    /// unit, clamped to the units it has; another symbol resets the unit and
    /// viewport as a symbol switch does.
    fn settle_unit_after_step(&mut self, previous_idx: usize) {
        if self.draft.active_idx == previous_idx {
            let max = crate::library::editor::symbol::state::max_part_number(self.primitive());
            self.draft.active_part = self.draft.active_part.clamp(1, max);
            self.gui.canvas_cache.clear();
        } else {
            self.reset_view_for_symbol_switch();
        }
    }

    /// Put the file back to the state it held at `revision` (#3894), as one
    /// undo step. `Ok(false)` when it still holds it. See
    /// `docs/PROVENANCE.md`, "Restoring a revision".
    pub(crate) fn restore_revision(
        &mut self,
        revision: u64,
    ) -> Result<bool, signex_engine::RevisionDropped> {
        let history = &self.draft.history;
        let trimmed = history.position() > history.undo_len();
        let steps = history.undo_steps();
        let target = match signex_engine::revision_point_of(steps, trimmed, revision)? {
            signex_engine::RevisionPoint::Now => return Ok(false),
            signex_engine::RevisionPoint::Before(at) => steps[at].clone(),
        };
        self.draft.end_move_run();
        let snap = self.snapshot();
        let previous_idx = self.draft.active_idx;
        self.draft.restore(target);
        // The step keeps the selection made on the state before it.
        self.commit_history(snap);
        self.gui.selected = None;
        self.draft.sync_dirty_to_history();
        self.settle_unit_after_step(previous_idx);
        Ok(true)
    }
}

impl signex_engine::StampedStep for SymbolHistorySnapshot {
    fn stamp(&self) -> &signex_engine::StepStamp {
        &self.stamp
    }

    fn stamp_mut(&mut self) -> &mut signex_engine::StepStamp {
        &mut self.stamp
    }
}

impl SymbolDocument {
    /// Give `provenance` to every step recorded after `mark` that has none
    /// yet (#3067). Returns how many took it.
    pub(crate) fn stamp_steps_after(
        &mut self,
        mark: signex_engine::StepMark,
        provenance: &Arc<signex_engine::StepProvenance>,
    ) -> usize {
        signex_engine::stamp_history_after(&mut self.draft.history, mark, provenance)
    }

    /// The applied steps whose last application left a revision after
    /// `since`, oldest first, each with the symbols it added, changed and
    /// removed and a renamed file as a `setting`.
    pub(crate) fn applied_steps_since(&self, since: u64) -> Vec<signex_engine::AppliedStep> {
        signex_engine::applied_steps(&self.draft.history, since, |step, next| {
            let before: Vec<&Symbol> = step.symbols.iter().map(|s| &**s).collect();
            let after: Vec<&Symbol> = match next {
                Some(next) => next.symbols.iter().map(|s| &**s).collect(),
                None => self.draft.file.symbols.iter().collect(),
            };
            let mut changes = signex_engine::ObjectChanges::default();
            signex_engine::diff_by_key("symbol", &before, &after, |s| s.uuid, &mut changes);
            let name_after = next.map_or(&self.draft.file.display_name, |n| &n.header.display_name);
            if step.header.display_name != *name_after {
                let setting = signex_engine::ObjectRef::new("setting", "display_name");
                changes.changed.push(setting);
            }
            changes
        })
    }
}
