//! The provenance of a sheet's history: stamping the steps a request made
//! and listing the applied ones.

use std::sync::Arc;

use signex_types::schematic::SchematicSheet;

use super::{AppliedStep, SheetCollections, StepMark, StepProvenance, sheet_changes};
use crate::Engine;
use crate::history::HistoryStep;

/// The kinds of sheet object whose change can change the netlist: parts,
/// wires, junctions, labels, sheet symbols, buses, bus entries and the
/// directives (a Compile Mask among them).
const NET_KINDS: &[&str] = &[
    "symbol",
    "wire",
    "junction",
    "label",
    "sheet_symbol",
    "bus",
    "bus_entry",
    "directive",
];

/// One applied step's sheet right before and right after it (#4074).
#[derive(Debug, Clone)]
pub struct StepSheets {
    /// The revision the step left the sheet at.
    pub revision: u64,
    pub before: SchematicSheet,
    pub after: SchematicSheet,
}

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

    /// The sheet right before and right after each step
    /// [`Self::applied_steps_since`] lists that added, changed or removed an
    /// object that can change the netlist (#4074); a step that touched none
    /// is left out. Copies two sheets per such step: for a read made when
    /// it is asked for, never kept.
    pub fn net_steps_since(&self, since: u64) -> Vec<StepSheets> {
        let edits = self.applied_edits();
        let now = self.committed_document();
        let now_collections = SheetCollections::of(now);
        let mut out = Vec::new();
        for (at, entry) in edits.iter().enumerate() {
            if entry.stamp.applied_at() <= since {
                continue;
            }
            let next = edits.get(at + 1);
            let after = next.map(|next| next.snapshot.collections());
            let changes = sheet_changes(
                &entry.snapshot.collections(),
                after.as_ref().unwrap_or(&now_collections),
            );
            let touched = (changes.added.iter())
                .chain(&changes.changed)
                .chain(&changes.removed)
                .any(|object| NET_KINDS.contains(&object.kind));
            if !touched {
                continue;
            }
            out.push(StepSheets {
                revision: entry.stamp.applied_at(),
                before: entry.snapshot.to_sheet(),
                after: next.map_or_else(|| now.clone(), |next| next.snapshot.to_sheet()),
            });
        }
        out
    }
}
