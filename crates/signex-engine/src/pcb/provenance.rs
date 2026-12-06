//! Who made each board step and what it touched (#3067). A step's stamp and
//! objects are kept by timeline position, beside its labels and groups, and
//! the objects are read from the patches the step made when it ran: the
//! history holds inverse commands, not board states to compare.

use std::sync::Arc;

use super::{BoardEngine, BoardItemId, BoardPatch, BoardPatchKind};
use crate::provenance::{
    AppliedStep, ObjectChanges, ObjectRef, StepMark, StepProvenance, StepStamp,
};

/// One board step's stamp and the objects it added, changed and removed.
#[derive(Debug, Clone)]
pub(crate) struct BoardStepStamp {
    stamp: StepStamp,
    changes: ObjectChanges,
}

impl BoardEngine {
    /// The step just recorded made `patches` and left the board at the
    /// current revision.
    pub(super) fn stamp_recorded(&mut self, patches: &[BoardPatch]) {
        let stamp = BoardStepStamp {
            stamp: StepStamp::recorded(self.revision()),
            changes: board_changes(patches),
        };
        self.stamps.insert(self.position(), stamp);
    }

    /// The step just redone left the board at the current revision.
    pub(super) fn stamp_redone(&mut self) {
        let revision = self.revision();
        let at = self.position();
        if let Some(step) = self.stamps.get_mut(&at) {
            step.stamp = step.stamp.clone().reapplied(revision);
        }
    }

    /// Give `provenance` to every step, undone ones included, recorded after
    /// `mark` that has none yet. Returns how many took it.
    pub fn stamp_steps_after(&mut self, mark: StepMark, provenance: &Arc<StepProvenance>) -> usize {
        self.stamps
            .values_mut()
            .map(|step| step.stamp.stamp_after(mark, provenance))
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
            .filter(|(at, step)| step.stamp.is_after(mark) && !self.groups.contains_key(at))
            .map(|(at, _)| *at)
            .collect();
        for at in &fresh {
            self.groups.insert(*at, group);
        }
        fresh.len()
    }

    /// The applied steps (the undo stack, oldest first) whose last
    /// application left a revision after `since`, each with the objects it
    /// added, changed and removed. `since = 0` lists every kept step.
    pub fn applied_steps_since(&self, since: u64) -> Vec<AppliedStep> {
        let position = self.position();
        let oldest = position.saturating_sub(self.undo_len());
        // Half-open: with nothing applied `oldest == position`, and an
        // inclusive `oldest + 1..=position` would start past its end.
        self.stamps
            .range(oldest + 1..position + 1)
            .map(|(_, step)| step)
            .filter(|step| step.stamp.applied_at() > since)
            .map(|step| AppliedStep {
                revision: step.stamp.applied_at(),
                provenance: step.stamp.provenance(),
                changes: step.changes.clone(),
            })
            .collect()
    }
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
