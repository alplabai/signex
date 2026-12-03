//! The provenance of a sheet's history: stamping the steps a request made
//! and listing the applied ones.

use std::sync::Arc;

use super::{AppliedStep, SheetCollections, StepMark, StepProvenance, sheet_changes};
use crate::Engine;
use crate::history::HistoryStep;

impl Engine {
    /// Give `provenance` to every step recorded after `mark` that has none
    /// yet, on either stack. Returns how many took it.
    pub fn stamp_steps_after(&mut self, mark: StepMark, provenance: &Arc<StepProvenance>) -> usize {
        self.history
            .states_mut()
            .filter_map(|step| match step {
                HistoryStep::Edit(entry) => Some(entry.stamp.stamp_after(mark, provenance)),
                HistoryStep::Pick(_) => None,
            })
            .filter(|took| *took)
            .count()
    }

    /// Put every edit step recorded after `mark` that has no undo group yet
    /// into `group`, on either stack. Returns how many took it. A step that
    /// already has a group (one the run itself minted) keeps it.
    pub fn group_steps_after(&mut self, mark: StepMark, group: crate::UndoGroupId) -> usize {
        self.history
            .states_mut()
            .filter_map(|step| match step {
                HistoryStep::Edit(entry) if entry.group.is_none() && entry.stamp.is_after(mark) => {
                    entry.group = Some(group);
                    Some(())
                }
                _ => None,
            })
            .count()
    }

    /// The applied steps (the undo stack, oldest first) whose last
    /// application left a revision after `since`, each with the objects it
    /// added, changed and removed. Net-class picks change nothing on the
    /// sheet and are not listed. `since = 0` lists every kept step.
    pub fn applied_steps_since(&self, since: u64) -> Vec<AppliedStep> {
        let edits: Vec<_> = self
            .history
            .undo_steps()
            .iter()
            .filter_map(|step| match step {
                HistoryStep::Edit(entry) => Some(&**entry),
                HistoryStep::Pick(_) => None,
            })
            .collect();
        let now = SheetCollections::of(self.committed_document());
        edits
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.stamp.applied_at() > since)
            .map(|(at, entry)| {
                // A step's snapshot is the sheet before it; the sheet after
                // it is the next step's snapshot, or the sheet now.
                let after = edits.get(at + 1).map(|next| next.snapshot.collections());
                AppliedStep {
                    revision: entry.stamp.applied_at(),
                    provenance: entry.stamp.provenance(),
                    changes: sheet_changes(
                        &entry.snapshot.collections(),
                        after.as_ref().unwrap_or(&now),
                    ),
                }
            })
            .collect()
    }
}
