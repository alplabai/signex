use signex_types::schematic::{ChannelRepeat, SchematicSheet};

use crate::EngineError;
use crate::exec::live_edit::joined_patches;
use crate::patch::{DocumentPatch, PatchPair};

use super::Engine;
use super::history_snapshot::SheetSnapshot;

#[derive(Debug)]
pub(super) struct HistoryEntry {
    pub snapshot: SheetSnapshot,
    pub patch_pair: PatchPair,
    /// Set when this entry is one sheet's share of a project-wide step; the
    /// app undoes/redoes every sheet carrying the same id together.
    pub group: Option<UndoGroupId>,
    /// Who made the step and the revision it left (#3067); travels with
    /// the step through undo and redo.
    pub stamp: crate::provenance::StepStamp,
}

/// A net-class pick made from this sheet. The class table is project data
/// (`NetClassHistory`), so the marker only fixes the pick's place among the
/// sheet's own steps; the app steps the project when it comes up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClassPickMarker {
    /// The project whose class table the pick changed (the app's project id).
    pub project: u32,
    /// The pick's step in that project's class history.
    pub step: crate::NetClassStepId,
}

impl ClassPickMarker {
    /// The step id of a dead marker: class history ids count up from 0, so
    /// none ever reaches it.
    pub const DEAD_STEP: crate::NetClassStepId = crate::NetClassStepId::MAX;

    /// This marker, no longer able to match any class step.
    pub const fn dead(self) -> Self {
        Self {
            step: Self::DEAD_STEP,
            ..self
        }
    }
}

/// One step of the sheet's timeline: an edit of the sheet, or a marker that
/// changes nothing on it.
#[derive(Debug)]
pub(super) enum HistoryStep {
    Edit(Box<HistoryEntry>),
    Pick(ClassPickMarker),
}

impl HistoryStep {
    pub(super) fn group(&self) -> Option<UndoGroupId> {
        match self {
            Self::Edit(entry) => entry.group,
            Self::Pick(_) => None,
        }
    }

    fn marker(&self) -> Option<ClassPickMarker> {
        match self {
            Self::Pick(marker) => Some(*marker),
            Self::Edit(_) => None,
        }
    }

    #[cfg(test)]
    pub(super) fn edit(&self) -> &HistoryEntry {
        match self {
            Self::Edit(entry) => entry,
            Self::Pick(_) => panic!("a marker, not an edit"),
        }
    }
}

/// The snapshot of the newest edit on `steps`, markers skipped, to share
/// collections with.
fn last_snapshot(steps: &[HistoryStep]) -> Option<&SheetSnapshot> {
    steps.iter().rev().find_map(|step| match step {
        HistoryStep::Edit(entry) => Some(&entry.snapshot),
        HistoryStep::Pick(_) => None,
    })
}

/// Identifies one project-wide undo step (e.g. an annotate run) whose
/// per-sheet history entries must be undone and redone together. The engine
/// only stamps and reports it; coordinating sheets is the app's job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UndoGroupId(u64);

impl UndoGroupId {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// The raw value, as an agent names the group in `revert`.
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// The parameter cell a run of keystrokes is editing, and where the history
/// stood right after the run's entry was recorded.
#[derive(Debug)]
pub(super) struct FieldEditRun {
    symbol_id: uuid::Uuid,
    key: String,
    position: usize,
}

impl Engine {
    /// Record a `SetSymbolField` edit. Consecutive edits of the same cell
    /// share the one history entry the first of them recorded, so typing a
    /// value is one undo step while every keystroke is already in the
    /// document. The run ends when anything else lands in the history, when
    /// another cell is edited, on undo/redo, or on
    /// [`Engine::end_field_edit_run`].
    pub(crate) fn record_field_edit(
        &mut self,
        before: SchematicSheet,
        patch_pair: PatchPair,
        symbol_id: uuid::Uuid,
        key: &str,
    ) {
        if self.history_suppressed {
            self.record_history(before, patch_pair);
            return;
        }
        if self.continues_field_edit_run(symbol_id, key) {
            // The run rewrites the entry the history already ends in, so a
            // save taken at this position no longer matches the document.
            self.history.forget_if_current();
            let revision = self.revision;
            if let Some(HistoryStep::Edit(entry)) = self.history.undo_steps_mut().last_mut() {
                entry.stamp.moved_to(revision);
                // Undo reports all the run changed, as a label rename's
                // commit adds the net parameters to it.
                entry.patch_pair.document |= patch_pair.document;
            }
        } else {
            self.record_history(before, patch_pair);
            self.field_edit_run = Some(FieldEditRun {
                symbol_id,
                key: key.to_string(),
                position: self.undo_position(),
            });
        }
    }

    /// Whether an edit of cell `key` of `symbol_id` recorded now would join
    /// the open typing run rather than start a step of its own.
    pub(crate) fn continues_field_edit_run(&self, symbol_id: uuid::Uuid, key: &str) -> bool {
        !self.history.can_redo()
            && self.field_edit_run.as_ref().is_some_and(|run| {
                run.symbol_id == symbol_id && run.key == key && run.position == self.undo_position()
            })
    }

    /// Close the current cell-typing run: the next edit of the same cell
    /// starts a new undo step. Enter, closing the Parameter Manager.
    pub fn end_field_edit_run(&mut self) {
        self.field_edit_run = None;
    }

    /// The document now matches the file just written: remember this point
    /// of the history, so undoing or redoing back to it is clean again.
    pub fn mark_saved(&mut self) {
        self.commit_live_edit();
        self.history.mark_saved();
    }

    /// The file holds something no step of this history reproduces (a save
    /// whose snapshot the document has moved past): nothing is clean until
    /// the next [`Engine::mark_saved`].
    pub fn forget_save_point(&mut self) {
        self.history.forget();
    }

    /// Does the document equal the last saved or loaded state, judged by
    /// the history alone? Undo and redo move this both ways; an edit made
    /// below the save point makes it unreachable until the next save.
    pub fn is_at_save_point(&self) -> bool {
        // A marker between the save and now changed nothing on the sheet.
        !self
            .history
            .is_dirty_past(|step| matches!(step, HistoryStep::Pick(_)))
    }

    /// Record a net-class pick made from this sheet. It is a step of the
    /// timeline (undone and redone in order, evicted by the depth) that
    /// never touches the document or its save point, and it keeps the
    /// sheet's redo branch: a pick does not change the sheet.
    pub fn record_class_pick(&mut self, marker: ClassPickMarker) {
        self.commit_live_edit();
        self.field_edit_run = None;
        let dropped = self.history.record_inert(HistoryStep::Pick(marker));
        self.note_trimmed(dropped.as_ref().and_then(HistoryStep::group));
    }

    /// The marker on top of the undo (`undo`) or redo stack, if the next step
    /// that way is one. [`Engine::undo`] and [`Engine::redo`] refuse to step
    /// over it: the caller applies or drops it, then
    /// [`Engine::pass_class_pick`]s.
    pub fn next_class_pick(&self, undo: bool) -> Option<ClassPickMarker> {
        let steps = if undo {
            self.history.undo_steps()
        } else {
            self.history.redo_steps()
        };
        steps.last().and_then(HistoryStep::marker)
    }

    /// Move the marker on top of the undo (`undo`) or redo stack to the other
    /// one. `false` when the top step is not a marker.
    pub fn pass_class_pick(&mut self, undo: bool) -> bool {
        let Some(marker) = self.next_class_pick(undo) else {
            return false;
        };
        self.field_edit_run = None;
        let pushed_out = self.group_pushed_out(undo);
        let moved = self.history.step(HistoryStep::Pick(marker), undo).is_some();
        self.note_trimmed(pushed_out);
        moved
    }

    /// [`Engine::pass_class_pick`] for a marker the caller found dead: it
    /// moves over as a marker that can never match a class step again, so a
    /// later change of the project's history cannot bring it back to life.
    pub fn pass_dead_class_pick(&mut self, undo: bool) -> bool {
        let Some(marker) = self.next_class_pick(undo) else {
            return false;
        };
        self.field_edit_run = None;
        let pushed_out = self.group_pushed_out(undo);
        let moved = (self.history)
            .step(HistoryStep::Pick(marker.dead()), undo)
            .is_some();
        self.note_trimmed(pushed_out);
        moved
    }

    /// Take the marker on top of the undo stack off the timeline as if the
    /// pick never happened (`revert` of the command's group that made it,
    /// #4078): no redo brings it back. `false` when the top step is not a
    /// marker.
    pub fn discard_class_pick(&mut self) -> bool {
        if !self.pass_class_pick(true) {
            return false;
        }
        self.history.discard_top();
        true
    }

    /// The steps one way from the top, newest first: `None` for an edit of
    /// the sheet, the marker for a pick.
    pub fn steps_from_top(&self, undo: bool) -> impl Iterator<Item = Option<ClassPickMarker>> + '_ {
        let steps = if undo {
            self.history.undo_steps()
        } else {
            self.history.redo_steps()
        };
        steps.iter().rev().map(HistoryStep::marker)
    }

    /// The group of the next edit one way, past the markers `is_dead` calls
    /// dead, moving nothing. `None` when a live marker or an ungrouped edit
    /// comes first.
    pub fn group_past_dead_picks(
        &self,
        undo: bool,
        is_dead: impl Fn(ClassPickMarker) -> bool,
    ) -> Option<UndoGroupId> {
        let steps = if undo {
            self.history.undo_steps()
        } else {
            self.history.redo_steps()
        };
        for step in steps.iter().rev() {
            match step.marker() {
                Some(marker) if is_dead(marker) => {}
                Some(_) => return None,
                None => return step.group(),
            }
        }
        None
    }

    /// Whether a pick marker of project `project` naming one of `steps` is
    /// on either stack (#4078): the sheet's share of a grouped class step.
    pub fn holds_class_pick(&self, project: u32, steps: &[crate::NetClassStepId]) -> bool {
        (self.history.states())
            .filter_map(HistoryStep::marker)
            .any(|marker| marker.project == project && steps.contains(&marker.step))
    }

    /// Is there an edit of the sheet (not just a marker) to undo or redo?
    pub fn has_document_step(&self, undo: bool) -> bool {
        self.steps_from_top(undo).any(|marker| marker.is_none())
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// How many undo steps this sheet keeps; see [`Engine::set_undo_depth`].
    pub fn undo_depth(&self) -> usize {
        self.history.cap()
    }

    /// Keep `depth` undo steps from now on (the `undo_depth` setting).
    /// Lowering it drops the oldest steps at once; a save point that falls
    /// off the bottom is gone, so the sheet stays dirty until the next save.
    pub fn set_undo_depth(&mut self, depth: usize) {
        let cap = depth.max(1);
        let far = |steps: &[HistoryStep]| {
            let cut = steps.len().saturating_sub(cap);
            steps[..cut]
                .iter()
                .filter_map(HistoryStep::group)
                .collect::<Vec<_>>()
        };
        let mut dropped = far(self.history.undo_steps());
        dropped.extend(far(self.history.redo_steps()));
        self.history.set_cap(depth);
        self.note_trimmed(dropped);
    }

    /// Whether the undo depth took older entries of `group` while the
    /// history still holds newer ones (#4166): it cannot go back whole.
    pub fn is_group_trimmed(&self, group: UndoGroupId) -> bool {
        self.trimmed_groups.contains(&group) && self.holds_group(group)
    }

    /// The group of the entry a step about to land on the other stack (the
    /// redo stack for an undo) pushes off its far end, if it is full.
    fn group_pushed_out(&self, undo: bool) -> Option<UndoGroupId> {
        let stack = if undo {
            self.history.redo_steps()
        } else {
            self.history.undo_steps()
        };
        let full = stack.len() >= self.history.cap();
        stack.first().filter(|_| full).and_then(HistoryStep::group)
    }

    /// `dropped`, the groups of entries the history just let go, are
    /// trimmed where it still holds an entry of them (#4166).
    fn note_trimmed(&mut self, dropped: impl IntoIterator<Item = UndoGroupId>) {
        for group in dropped {
            if self.holds_group(group) {
                self.trimmed_groups.insert(group);
            }
        }
    }

    /// Whether any undo entry still belongs to `group`.
    pub fn has_undo_group(&self, group: UndoGroupId) -> bool {
        self.history
            .undo_steps()
            .iter()
            .any(|step| step.group() == Some(group))
    }

    /// Whether any undo or redo entry still belongs to `group`.
    pub fn holds_group(&self, group: UndoGroupId) -> bool {
        let undo = self.history.undo_steps().iter();
        undo.chain(self.history.redo_steps())
            .any(|step| step.group() == Some(group))
    }

    /// How many undo entries of `group` sit on top of the stack one after
    /// another (#4146): one Undo of the group takes back all of them.
    pub fn undo_group_top_len(&self, group: UndoGroupId) -> usize {
        let undo = self.history.undo_steps().iter().rev();
        undo.take_while(|step| step.group() == Some(group)).count()
    }

    /// [`Self::undo_group_top_len`] read past the markers on top that
    /// `is_dead` calls dead, as [`Self::group_past_dead_picks`] reads them:
    /// the run one Undo of the group moves once those are passed.
    pub fn undo_group_top_len_past_dead_picks(
        &self,
        group: UndoGroupId,
        is_dead: impl Fn(ClassPickMarker) -> bool,
    ) -> usize {
        let mut undo = self.history.undo_steps().iter().rev().peekable();
        while undo
            .next_if(|step| step.marker().is_some_and(&is_dead))
            .is_some()
        {}
        undo.take_while(|step| step.group() == Some(group)).count()
    }

    /// How many undo entries belong to `group` in all. More than
    /// [`Self::undo_group_top_len`] means a later step sits between them.
    pub fn undo_group_len(&self, group: UndoGroupId) -> usize {
        let undo = self.history.undo_steps().iter();
        undo.filter(|step| step.group() == Some(group)).count()
    }

    /// Group of the entry the next [`Engine::undo`] would revert, if any.
    pub fn next_undo_group(&self) -> Option<UndoGroupId> {
        self.history
            .undo_steps()
            .last()
            .and_then(HistoryStep::group)
    }

    /// Group of the entry the next [`Engine::redo`] would restore, if any.
    pub fn next_redo_group(&self) -> Option<UndoGroupId> {
        self.history
            .redo_steps()
            .last()
            .and_then(HistoryStep::group)
    }

    /// Take the next undo (`undo`) or redo step out of its group, so it moves
    /// on its own from now on. For a step the app moves alone, apart from the
    /// other members of its group.
    pub fn ungroup_next_step(&mut self, undo: bool) {
        let steps = if undo {
            self.history.undo_steps_mut()
        } else {
            self.history.redo_steps_mut()
        };
        if let Some(HistoryStep::Edit(entry)) = steps.last_mut() {
            entry.group = None;
        }
    }

    /// The newest designator of sheet symbol `id` on the undo stack that is
    /// not a `Repeat(...)`: what switching its repeat off goes back to.
    pub fn earlier_plain_sheet_name(&self, id: uuid::Uuid) -> Option<&str> {
        self.history.undo_steps().iter().rev().find_map(|step| {
            let HistoryStep::Edit(entry) = step else {
                return None;
            };
            let name = entry.snapshot.child_sheet(id)?.name.trim();
            (!name.is_empty() && ChannelRepeat::parse(name).is_none()).then_some(name)
        })
    }

    /// Monotonic position in the edit timeline: how many recorded edits
    /// are currently applied, counting any evicted by the history cap.
    /// Undo lowers it, redo raises it, a new edit raises it and drops
    /// the redo branch. App-level state that interleaves with engine
    /// history (net colours) stamps itself with this to order undo.
    pub fn undo_position(&self) -> usize {
        self.history.position()
    }

    /// An undo or redo swaps in a snapshot; connectivity moves with it when
    /// the step being replayed touched any electrical collection.
    fn note_history_step(&mut self, patch_pair: PatchPair) {
        if patch_pair.document.intersects(DocumentPatch::ELECTRICAL) {
            self.bump_connectivity_revision();
        }
    }

    /// Install a history snapshot as the document and return the one it
    /// replaced. The document id is the live one, not the snapshot's: a Save
    /// As re-keyed it, and an undo past that must not bring the old id back
    /// (#2172).
    fn swap_in_snapshot(&mut self, snapshot: SheetSnapshot) -> SchematicSheet {
        let mut restored = snapshot.into_sheet();
        restored.uuid = self.document.uuid;
        std::mem::replace(&mut self.document, restored)
    }

    pub fn undo(&mut self) -> Result<Option<PatchPair>, EngineError> {
        self.commit_live_edit();
        self.field_edit_run = None;
        // An empty stack, or a marker the app has yet to step, changes
        // nothing, so it moves no revision.
        if self.next_class_pick(true).is_some() {
            return Ok(None);
        }
        let Some(HistoryStep::Edit(entry)) = self.history.begin_step(true) else {
            return Ok(None);
        };
        self.bump_revision();

        let patch_pair = entry.patch_pair;
        self.note_history_step(patch_pair);
        let stamp = entry.stamp;
        let group = entry.group;
        let redo_snapshot = self.swap_in_snapshot(entry.snapshot);
        let redo_snapshot =
            SheetSnapshot::capture(redo_snapshot, last_snapshot(self.history.redo_steps()));
        let pushed_out = self.group_pushed_out(true);
        self.history.finish_step(
            HistoryStep::Edit(Box::new(HistoryEntry {
                snapshot: redo_snapshot,
                patch_pair,
                group,
                stamp,
            })),
            true,
        );
        self.note_trimmed(pushed_out);
        Ok(Some(patch_pair))
    }

    /// Undo the top entry when it belongs to `group`, and forget it: it does
    /// not land on the redo stack. For a grouped run that failed halfway and
    /// was reported as never having happened, so no Redo can bring half of it
    /// back. `None` (nothing changed) when the top entry is not `group`'s.
    /// A value being typed lands after it as its own step; one the undone
    /// sheet refuses is dropped with a notice, so `Err` means nothing moved
    /// (#4176).
    pub fn discard_undo_group_top(
        &mut self,
        group: UndoGroupId,
    ) -> Result<Option<PatchPair>, EngineError> {
        if self.next_undo_group() != Some(group) {
            return Ok(None);
        }
        let typed = self.set_aside_live_edit();
        let patch_pair = match self.undo() {
            Ok(patch_pair) => patch_pair,
            Err(error) => {
                self.land_set_aside_edit(typed, None)?;
                return Err(error);
            }
        };
        self.history.discard_top();
        let landed = self.land_set_aside_edit(typed, patch_pair)?;
        #[cfg(any(test, feature = "test-support"))]
        self.take_discard_fault()?;
        Ok(landed)
    }

    /// [`Self::discard_undo_group_top`] for every entry of `group` on top:
    /// a value being typed is set aside once and lands after the last of
    /// them, never between two of them, so it cannot stop the take-back
    /// part-way (#4176). The patch covers every step and the landed value;
    /// `None` when the top entry is not `group`'s. `Err` means nothing
    /// moved, apart from a fault [`Self::fail_next_discard`] planted, which
    /// fires after the first step went.
    pub fn discard_undo_group(
        &mut self,
        group: UndoGroupId,
    ) -> Result<Option<PatchPair>, EngineError> {
        if self.next_undo_group() != Some(group) {
            return Ok(None);
        }
        let typed = self.set_aside_live_edit();
        let mut undone: Option<PatchPair> = None;
        while self.next_undo_group() == Some(group) {
            let step = match self.undo() {
                Ok(Some(step)) => step,
                Ok(None) => break,
                Err(error) => {
                    self.land_set_aside_edit(typed, undone)?;
                    return Err(error);
                }
            };
            self.history.discard_top();
            undone = joined_patches(undone, Some(step));
            #[cfg(any(test, feature = "test-support"))]
            if let Err(error) = self.take_discard_fault() {
                self.land_set_aside_edit(typed, undone)?;
                return Err(error);
            }
        }
        self.land_set_aside_edit(typed, undone)
    }

    /// Test seam (#4176): the next [`Self::discard_undo_group_top`],
    /// [`Self::discard_undo_group`] or [`Self::discard_undo_top`] undoes and
    /// drops a step, then reads as an error, so a caller's handling of a
    /// discard that failed after the sheet moved can be tested. Product code
    /// never calls it.
    #[cfg(any(test, feature = "test-support"))]
    pub fn fail_next_discard(&mut self) {
        self.discard_fault = true;
    }

    /// The fault [`Self::fail_next_discard`] planted, once.
    #[cfg(any(test, feature = "test-support"))]
    fn take_discard_fault(&mut self) -> Result<(), EngineError> {
        if std::mem::take(&mut self.discard_fault) {
            return Err(EngineError::ItemLocked {
                references: vec!["a drawing (a discard fault planted by a test)".to_string()],
                action: "edited",
            });
        }
        Ok(())
    }

    /// [`Self::discard_undo_group_top`] for a run that stamped no group: the
    /// caller knows the top entry is the one it just recorded. `None` when
    /// there was nothing to undo. `Err` only when nothing moved (#4176).
    pub fn discard_undo_top(&mut self) -> Result<Option<PatchPair>, EngineError> {
        // An open drawing-field edit is the user's typing, not the step to
        // discard: it lands as its own step after the discard.
        let typed = self.set_aside_live_edit();
        let patch_pair = match self.undo() {
            Ok(patch_pair) => patch_pair,
            Err(error) => {
                self.land_set_aside_edit(typed, None)?;
                return Err(error);
            }
        };
        if patch_pair.is_some() {
            self.history.discard_top();
        }
        let landed = self.land_set_aside_edit(typed, patch_pair)?;
        #[cfg(any(test, feature = "test-support"))]
        self.take_discard_fault()?;
        Ok(landed)
    }

    pub fn redo(&mut self) -> Result<Option<PatchPair>, EngineError> {
        self.commit_live_edit();
        self.field_edit_run = None;
        // As in `undo`: nothing to move, no revision.
        if self.next_class_pick(false).is_some() {
            return Ok(None);
        }
        let Some(HistoryStep::Edit(entry)) = self.history.begin_step(false) else {
            return Ok(None);
        };
        self.bump_revision();

        let patch_pair = entry.patch_pair;
        self.note_history_step(patch_pair);
        let stamp = entry.stamp.reapplied(self.revision);
        let group = entry.group;
        let undo_snapshot = self.swap_in_snapshot(entry.snapshot);
        let undo_snapshot =
            SheetSnapshot::capture(undo_snapshot, last_snapshot(self.history.undo_steps()));
        let pushed_out = self.group_pushed_out(false);
        self.history.finish_step(
            HistoryStep::Edit(Box::new(HistoryEntry {
                snapshot: undo_snapshot,
                patch_pair,
                group,
                stamp,
            })),
            false,
        );
        self.note_trimmed(pushed_out);
        Ok(Some(patch_pair))
    }

    pub(crate) fn record_history(&mut self, snapshot: SchematicSheet, patch_pair: PatchPair) {
        self.record_grouped_history(snapshot, patch_pair, None);
    }

    pub(crate) fn record_grouped_history(
        &mut self,
        snapshot: SchematicSheet,
        patch_pair: PatchPair,
        group: Option<UndoGroupId>,
    ) {
        self.record_history_opened(snapshot, patch_pair, group, None);
    }

    /// [`Self::record_grouped_history`] for a step that began at `opened`
    /// (an open preview landing): its stamp keeps that time, so a request
    /// that lands it does not take it as its own (#3067).
    pub(crate) fn record_history_opened(
        &mut self,
        snapshot: SchematicSheet,
        patch_pair: PatchPair,
        group: Option<UndoGroupId>,
        opened: Option<crate::provenance::StepMark>,
    ) {
        // Inside `execute_batch` the individual commands must not each land
        // an entry: the batch pushes one coalesced entry of its own once the
        // loop is done. Skipping the redo clear below along with the push is
        // deliberate — a batch that turns out to have changed nothing records
        // nothing, so it must not consume a redoable step either. See
        // `exec/batch.rs` for why this is suppressed up front rather than
        // truncated away afterwards.
        if self.history_suppressed {
            self.absorb_into_transaction(patch_pair);
            return;
        }
        // An open preview is the step under this one (`exec/live_edit.rs`).
        self.commit_live_edit_under(&snapshot);

        // Share every collection the step left unchanged with the entry
        // before it, so a long history holds one copy of each.
        let snapshot = SheetSnapshot::capture(snapshot, last_snapshot(self.history.undo_steps()));
        // The new entry drops the redo branch (and a save point inside it)
        // and evicts the oldest entry past the cap.
        let stamp = match opened {
            Some(opened) => crate::provenance::StepStamp::opened_at(opened, self.revision),
            None => crate::provenance::StepStamp::recorded(self.revision),
        };
        let dropped = self
            .history
            .record(HistoryStep::Edit(Box::new(HistoryEntry {
                snapshot,
                patch_pair,
                group,
                stamp,
            })));
        self.note_trimmed(dropped.as_ref().and_then(HistoryStep::group));
    }
}
