//! Who made each board step and what it touched (#3067). A step's stamp and
//! objects are kept by timeline position, beside its labels and groups, and
//! the objects are read from the patches the step made when it ran: the
//! history holds inverse commands, not board states to compare.

use std::sync::Arc;

use signex_types::pcb::PcbBoard;

use super::{BoardCommandError, BoardEngine, BoardItemId, BoardPatch, BoardPatchKind};
use crate::provenance::{
    AppliedStep, ObjectChanges, ObjectRef, RevisionDropped, RevisionPoint, StepMark,
    StepProvenance, StepStamp, revision_point,
};

/// One command's row of a board step: its stamp and the objects it added,
/// changed and removed. A step has one row, or one per command folded into
/// it (#4166, `pcb/fold.rs`).
#[derive(Debug, Clone)]
pub(crate) struct BoardStepStamp {
    stamp: StepStamp,
    changes: ObjectChanges,
    /// The undo label the command's own step had, kept once it folded into
    /// another step (#4166); `None` reads the step's label.
    label: Option<String>,
}

impl BoardStepStamp {
    /// Whether the row was recorded after `mark`.
    pub(super) fn is_after(&self, mark: StepMark) -> bool {
        self.stamp.is_after(mark)
    }

    /// Keep `label` as this row's own, unless it has one.
    pub(super) fn keep_label(&mut self, label: Option<&str>) {
        if self.label.is_none() {
            self.label = label.map(str::to_string);
        }
    }
}

/// One row of a board's applied steps (#4166): an applied step, or one of
/// the commands folded into one, with the undo label and group it carries.
#[derive(Debug, Clone)]
pub struct BoardStepRow {
    pub step: AppliedStep,
    pub label: Option<String>,
    pub group: Option<crate::UndoGroupId>,
}

impl BoardEngine {
    /// The step just recorded made `patches` and left the board at the
    /// current revision.
    pub(super) fn stamp_recorded(&mut self, patches: &[BoardPatch]) {
        let stamp = BoardStepStamp {
            stamp: StepStamp::recorded(self.revision()),
            changes: board_changes(patches),
            label: None,
        };
        self.stamps.insert(self.position(), vec![stamp]);
    }

    /// The step just redone left the board at the current revision: every
    /// command folded into it was reapplied with it.
    pub(super) fn stamp_redone(&mut self) {
        let revision = self.revision();
        let at = self.position();
        for row in self.stamps.get_mut(&at).into_iter().flatten() {
            row.stamp = row.stamp.clone().reapplied(revision);
        }
    }

    /// Give `provenance` to every step, undone ones included, recorded after
    /// `mark` that has none yet. Returns how many took it.
    pub fn stamp_steps_after(&mut self, mark: StepMark, provenance: &Arc<StepProvenance>) -> usize {
        self.stamps
            .values_mut()
            .flatten()
            .map(|row| row.stamp.stamp_after(mark, provenance))
            .filter(|took| *took)
            .count()
    }

    /// Put every step recorded after `mark` that has no undo group yet into
    /// `group` (as [`Self::execute_grouped`] does for one). Returns how many
    /// took it.
    pub fn group_steps_after(&mut self, mark: StepMark, group: crate::UndoGroupId) -> usize {
        let fresh: Vec<usize> = self
            .stamps
            .iter()
            .filter(|(at, rows)| {
                rows.last().is_some_and(|row| row.stamp.is_after(mark))
                    && !self.groups.contains_key(at)
            })
            .map(|(at, _)| *at)
            .collect();
        for at in &fresh {
            self.groups.insert(*at, group);
        }
        fresh.len()
    }

    /// Whether the step Undo (`undo`), else Redo, would move next was
    /// recorded after `mark` (#4175): ordered against another history's
    /// step by when each was recorded. `false` with no such step.
    pub fn next_step_is_after(&self, undo: bool, mark: StepMark) -> bool {
        let (has, at) = if undo {
            (self.can_undo(), self.position())
        } else {
            (self.can_redo(), self.position() + 1)
        };
        has && (self.stamps.get(&at))
            .and_then(|rows| rows.last())
            .is_some_and(|row| row.is_after(mark))
    }

    /// Whether a step the history holds, applied or undone, was recorded
    /// after `mark`: a new edit made since then (#4175). A redo keeps a
    /// step's recording time, so it is not one.
    pub fn holds_step_recorded_after(&self, mark: StepMark) -> bool {
        (self.stamps.values().flatten()).any(|row| row.is_after(mark))
    }

    /// The applied steps (the undo stack, oldest first) whose last
    /// application left a revision after `since`, each with the objects it
    /// added, changed and removed. `since = 0` lists every kept step.
    /// A step that commands folded into lists one per command, oldest first.
    pub fn applied_steps_since(&self, since: u64) -> Vec<AppliedStep> {
        (self.applied_rows_since(since).into_iter())
            .map(|row| row.step)
            .collect()
    }

    /// [`Self::applied_steps_since`] with the undo label and group of each
    /// row (#4166): a command folded into a step keeps its own label.
    pub fn applied_rows_since(&self, since: u64) -> Vec<BoardStepRow> {
        let position = self.position();
        let oldest = position.saturating_sub(self.undo_len());
        // Half-open: with nothing applied `oldest == position`, and an
        // inclusive `oldest + 1..=position` would start past its end.
        self.stamps
            .range(oldest + 1..position + 1)
            .flat_map(|(at, rows)| rows.iter().map(move |row| (*at, row)))
            .filter(|(_, row)| row.stamp.applied_at() > since)
            .map(|(at, row)| BoardStepRow {
                step: AppliedStep {
                    revision: row.stamp.applied_at(),
                    provenance: row.stamp.provenance(),
                    changes: row.changes.clone(),
                },
                label: (row.label.clone()).or_else(|| self.labels.get(&at).cloned()),
                group: self.groups.get(&at).copied(),
            })
            .collect()
    }

    /// The board as it was at `revision` (#3915): `None` when it still is
    /// (no applied step is newer), else the state the newest applied step at
    /// or below `revision` left, made by running the undo steps of the newer
    /// ones, newest first, on a copy. Reads the history only; the rule is
    /// `docs/PROVENANCE.md`, "Restoring a revision".
    pub fn board_at_revision(
        &self,
        revision: u64,
    ) -> Result<Option<PcbBoard>, BoardAtRevisionError> {
        let steps = self.undo_steps();
        let position = self.position();
        let oldest = position.saturating_sub(steps.len());
        let rows = |at: usize| self.stamps.get(&at).map_or(&[][..], Vec::as_slice);
        // #4166: a state between two commands folded into one step is gone.
        let inside_fold = (oldest + 1..position + 1).any(|at| match rows(at) {
            [first, .., last] => {
                first.stamp.applied_at() <= revision && revision < last.stamp.applied_at()
            }
            _ => false,
        });
        if inside_fold {
            return Err(BoardAtRevisionError::Folded);
        }
        let applied = (oldest + 1..position + 1)
            .map(|at| rows(at).last().map_or(0, |row| row.stamp.applied_at()));
        let at = match revision_point(applied, oldest > 0, revision) {
            Ok(RevisionPoint::Now) => return Ok(None),
            Ok(RevisionPoint::Before(at)) => at,
            Err(RevisionDropped) => return Err(BoardAtRevisionError::Dropped),
        };
        let mut board = self.board().clone();
        for step in steps[at..].iter().rev() {
            for command in step.iter().cloned() {
                command
                    .apply(&mut board)
                    .map_err(BoardAtRevisionError::Replay)?;
            }
        }
        Ok(Some(board))
    }
}

/// Why [`BoardEngine::board_at_revision`] has no board to give.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum BoardAtRevisionError {
    /// The revision is older than every step the undo depth kept.
    #[error("the revision is older than the undo steps the board keeps")]
    Dropped,
    /// The revision lies between commands that joined one undo group and
    /// folded into one step (#4166): no step holds that state.
    #[error("the revision lies between commands joined into one undo step")]
    Folded,
    /// An undo step did not run on the copy.
    #[error("an undo step did not run: {0}")]
    Replay(BoardCommandError),
}

/// The objects a step's patches name: an item added, restored or deleted, an
/// item edited in place, or a board setting no item stands for.
fn board_changes(patches: &[BoardPatch]) -> ObjectChanges {
    let mut changes = ObjectChanges::default();
    for patch in patches {
        let items = patch.items.iter().map(|item| item_ref(*item));
        match patch.kind {
            BoardPatchKind::ItemsAdded | BoardPatchKind::ItemsRestored => {
                changes.added.extend(items);
            }
            BoardPatchKind::ItemsDeleted => changes.removed.extend(items),
            BoardPatchKind::FootprintMoved
            | BoardPatchKind::FootprintRotated
            | BoardPatchKind::FootprintFlipped
            | BoardPatchKind::ItemsReplaced
            | BoardPatchKind::PadsReplaced
            | BoardPatchKind::FootprintReplaced
            | BoardPatchKind::FootprintTextSet
            | BoardPatchKind::FootprintLinkSet
            | BoardPatchKind::FootprintLockSet
            | BoardPatchKind::FootprintPropertySet
            | BoardPatchKind::FootprintComponentSet
            | BoardPatchKind::ItemsLockSet
            | BoardPatchKind::RingsSet => changes.changed.extend(items),
            BoardPatchKind::OutlineReplaced => setting(&mut changes, "outline"),
            BoardPatchKind::BoardSketchReplaced => setting(&mut changes, "sketch"),
            BoardPatchKind::GridChanged => setting(&mut changes, "grid"),
            BoardPatchKind::SetupChanged => setting(&mut changes, "setup"),
            BoardPatchKind::OptionsChanged => setting(&mut changes, "options"),
            BoardPatchKind::LayerStackChanged => setting(&mut changes, "layer_stack"),
            BoardPatchKind::GraphicsChanged => setting(&mut changes, "drawings"),
            BoardPatchKind::PanelChanged => setting(&mut changes, "panel"),
            BoardPatchKind::BoardReplaced => setting(&mut changes, "contents"),
            BoardPatchKind::NetsChanged => {
                setting(&mut changes, "nets");
                changes.changed.extend(items);
            }
            BoardPatchKind::RoomsChanged => {
                setting(&mut changes, "rooms");
                changes.changed.extend(items);
            }
        }
    }
    settle(changes)
}

fn setting(changes: &mut ObjectChanges, name: &'static str) {
    changes.changed.push(ObjectRef::new("board", name));
}

/// Each object once, in the first place it was named: an object a step
/// added or removed is not also listed as changed.
fn settle(changes: ObjectChanges) -> ObjectChanges {
    fn unique(list: Vec<ObjectRef>, also_in: &[&[ObjectRef]]) -> Vec<ObjectRef> {
        let mut out: Vec<ObjectRef> = Vec::with_capacity(list.len());
        for object in list {
            if !out.contains(&object) && also_in.iter().all(|other| !other.contains(&object)) {
                out.push(object);
            }
        }
        out
    }
    let added = unique(changes.added, &[]);
    let removed = unique(changes.removed, &[]);
    let changed = unique(changes.changed, &[&added, &removed]);
    ObjectChanges {
        added,
        changed,
        removed,
    }
}

/// An item as the query names it.
fn item_ref(item: BoardItemId) -> ObjectRef {
    let (kind, id) = match item {
        BoardItemId::Footprint(id) => ("footprint", id),
        BoardItemId::Segment(id) => ("track", id),
        BoardItemId::Via(id) => ("via", id),
        BoardItemId::Zone(id) => ("zone", id),
        BoardItemId::Text(id) => ("text", id),
        BoardItemId::Arc(id) => ("arc", id),
        BoardItemId::FreePad(id) => ("free_pad", id),
        BoardItemId::Dimension(id) => ("dimension", id),
        BoardItemId::Graphic(id) => ("drawing", id),
    };
    ObjectRef::new(kind, id.to_string())
}

#[cfg(test)]
#[path = "provenance_tests.rs"]
mod tests;
