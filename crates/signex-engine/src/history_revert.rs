//! Reading a sheet's history for a step taken back on its own (#3895), or
//! several together (#3918), and for the sheet as it was at a revision
//! (#3894). Both only read: the caller
//! lands what they answer as a new step (`Command::ReplaceDocument`), so the
//! person can undo it. The rules are in `docs/AGENT_EDITS.md`, "Reverting an
//! older step", and `docs/PROVENANCE.md`, "Restoring a revision".

use std::collections::HashSet;

use signex_types::schematic::SchematicSheet;
use uuid::Uuid;

use crate::history::{HistoryEntry, HistoryStep};
use crate::provenance::{
    ObjectChanges, ObjectRef, RevisionDropped, RevisionPoint, SheetCollections, order_around,
    revision_point, same_objects, sheet_changes, take_back_objects, take_back_objects_at,
    without_objects,
};
use crate::{Engine, UndoGroupId};

/// A later step that touches an object the step being taken back touched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockingStep {
    /// The revision the later step left the sheet at.
    pub revision: u64,
    /// The catalog command that made it; `None` for a gesture or a panel edit.
    pub command: Option<String>,
    pub group: Option<UndoGroupId>,
    /// The objects both steps touch, in the later step's order.
    pub shared: Vec<ObjectRef>,
}

/// Why a step cannot be taken back on its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepRevertRefusal {
    /// No applied step of this sheet belongs to the group.
    NotInHistory,
    /// The group has more than one step on this sheet.
    Split,
    /// A later step touches an object the step touched.
    DependedOn(BlockingStep),
    /// The step changed the sheet's settings (paper, title block, net
    /// colours, ...), which are not objects to take back one by one.
    SheetSettings,
}

/// Every object `changes` names.
pub(crate) fn touched(changes: &ObjectChanges) -> impl Iterator<Item = &ObjectRef> {
    (changes.added.iter())
        .chain(&changes.changed)
        .chain(&changes.removed)
}

/// Whether `a` and `b` hold the same settings: everything but the object
/// collections, the id (a Save As re-keys the live sheet) and the embedded
/// library symbols (kept by [`Engine::sheet_without_step`] as they are now).
pub(crate) fn same_settings(a: &SchematicSheet, b: &SchematicSheet) -> bool {
    let bare = |sheet: &SchematicSheet| {
        let mut sheet = without_objects(sheet.clone());
        sheet.uuid = uuid::Uuid::nil();
        sheet.lib_symbols = Default::default();
        serde_json::to_value(sheet).ok()
    };
    matches!((bare(a), bare(b)), (Some(a), Some(b)) if a == b)
}

/// The ids of the objects `before` holds and `after` does not.
fn removed_ids(before: &SchematicSheet, after: &SchematicSheet) -> HashSet<Uuid> {
    let changes = sheet_changes(&SheetCollections::of(before), &SheetCollections::of(after));
    (changes.removed.iter())
        .filter_map(|object| Uuid::parse_str(&object.id).ok())
        .collect()
}

/// The sheet right before and right after the applied edit at `at`; `now`
/// is the sheet after the newest one.
fn around(
    edits: &[&HistoryEntry],
    at: usize,
    now: &SchematicSheet,
) -> (SchematicSheet, SchematicSheet) {
    let after = match edits.get(at + 1) {
        Some(next) => next.snapshot.to_sheet(),
        None => now.clone(),
    };
    (edits[at].snapshot.to_sheet(), after)
}

impl Engine {
    /// The applied edits, oldest first, net-class markers left out.
    pub(crate) fn applied_edits(&self) -> Vec<&HistoryEntry> {
        (self.history.undo_steps().iter())
            .filter_map(|step| match step {
                HistoryStep::Edit(entry) => Some(&**entry),
                HistoryStep::Pick(_) => None,
            })
            .collect()
    }

    /// The sheet with the step of `group` taken back and every later step
    /// kept (#3895), or why it cannot be. A step can be taken back on its own
    /// when no later step touches an object it touched and it changed only
    /// objects. The redo stack and what the person is doing are the caller's
    /// to judge. Reads the history only.
    pub fn sheet_without_step(
        &self,
        group: UndoGroupId,
    ) -> Result<SchematicSheet, StepRevertRefusal> {
        self.sheet_without_steps(&[group])
            .map_err(|(_, refusal)| refusal)
    }

    /// The sheet with the steps of every group of `groups` taken back
    /// together and every other later step kept (#3918): a change and the
    /// later steps that depend on it. Each group is judged as by
    /// [`Self::sheet_without_step`], but only against the later steps not
    /// in `groups`. A refusal names the group it is for. Reads the history
    /// only.
    pub fn sheet_without_steps(
        &self,
        groups: &[UndoGroupId],
    ) -> Result<SchematicSheet, (UndoGroupId, StepRevertRefusal)> {
        let edits = self.applied_edits();
        let mut steps: Vec<usize> = Vec::with_capacity(groups.len());
        for &group in groups {
            let mut ours = (edits.iter().enumerate())
                .filter(|(_, entry)| entry.group == Some(group))
                .map(|(at, _)| at);
            let Some(at) = ours.next() else {
                return Err((group, StepRevertRefusal::NotInHistory));
            };
            if ours.next().is_some() {
                return Err((group, StepRevertRefusal::Split));
            }
            steps.push(at);
        }
        let now = self.committed_document();
        for (&group, &at) in groups.iter().zip(&steps) {
            self.judge_step(&edits, at, &steps)
                .map_err(|refusal| (group, refusal))?;
        }
        // Newest first: an object a later listed step changed goes back to
        // what the earlier one left, then to what was before that.
        steps.sort_unstable();
        steps.reverse();
        let mut sheet = now.clone();
        for at in steps {
            let (before, after) = around(&edits, at, now);
            // A removed object comes back between the neighbours it stood
            // between; the older states place it against one that came
            // back since (`take_back_objects_at`).
            let order = order_around(&before, &removed_ids(&before, &after));
            let older: Vec<SheetCollections<'_>> = (edits[..at].iter().rev())
                .map(|entry| entry.snapshot.collections())
                .collect();
            take_back_objects_at(&before, &after, &mut sheet, &order, &older);
            // A symbol that comes back finds its embedded library symbol.
            for (key, symbol) in before.lib_symbols.iter() {
                (sheet.lib_symbols.entry(key.clone())).or_insert_with(|| symbol.clone());
            }
        }
        Ok(sheet)
    }

    /// Why the applied edit at `at` cannot be taken back with the edits at
    /// `listed`: a later edit not listed touches one of its objects, or it
    /// changed more than objects.
    fn judge_step(
        &self,
        edits: &[&HistoryEntry],
        at: usize,
        listed: &[usize],
    ) -> Result<(), StepRevertRefusal> {
        let now = self.committed_document();
        let changes_of = |index: usize| {
            let after = edits.get(index + 1).map(|next| next.snapshot.collections());
            let after = after.unwrap_or_else(|| SheetCollections::of(now));
            sheet_changes(&edits[index].snapshot.collections(), &after)
        };
        let ours = changes_of(at);
        let mine: HashSet<&ObjectRef> = touched(&ours).collect();
        for (later, entry) in edits.iter().enumerate().skip(at + 1) {
            if listed.contains(&later) {
                continue;
            }
            let theirs = changes_of(later);
            let shared: Vec<ObjectRef> = (touched(&theirs))
                .filter(|object| mine.contains(object))
                .cloned()
                .collect();
            if !shared.is_empty() {
                return Err(StepRevertRefusal::DependedOn(BlockingStep {
                    revision: entry.stamp.applied_at(),
                    command: entry.stamp.provenance().map(|p| p.command.clone()),
                    group: entry.group,
                    shared,
                }));
            }
        }
        let (before, after) = around(edits, at, now);
        // Taken back from the sheet right after it, the step must give the
        // sheet right before it, or it changed more than its objects.
        let mut probe = after.clone();
        take_back_objects(&before, &after, &mut probe);
        if !same_objects(&probe, &before) || !same_settings(&probe, &before) {
            return Err(StepRevertRefusal::SheetSettings);
        }
        Ok(())
    }

    /// The sheet as it was at `revision` (#3894): `None` when it still is
    /// (no applied step is newer), else the state the newest applied step at
    /// or below `revision` left. Refused when that state is older than the
    /// steps the undo depth kept. Reads the history only.
    pub fn sheet_at_revision(
        &self,
        revision: u64,
    ) -> Result<Option<SchematicSheet>, RevisionDropped> {
        let edits = self.applied_edits();
        // Net-class markers count in both: a dropped marker is a dropped step.
        let trimmed = self.history.position() > self.history.undo_len();
        let applied = edits.iter().map(|entry| entry.stamp.applied_at());
        Ok(match revision_point(applied, trimmed, revision)? {
            RevisionPoint::Now => None,
            RevisionPoint::Before(at) => {
                let mut sheet = edits[at].snapshot.to_sheet();
                // The live id, as an undo installs it (#2172).
                sheet.uuid = self.document.uuid;
                Some(sheet)
            }
        })
    }

    /// Whether `sheet` is this sheet as it is now, objects, settings, id and
    /// embedded library symbols alike: landing it would change nothing, so a
    /// take-back that answers it lands nothing (#4148 review).
    pub fn holds_sheet(&self, sheet: &SchematicSheet) -> bool {
        let value = |sheet: &SchematicSheet| serde_json::to_value(sheet).ok();
        matches!((value(&self.document), value(sheet)), (Some(a), Some(b)) if a == b)
    }
}

#[cfg(test)]
#[path = "history_revert_tests.rs"]
mod tests;
