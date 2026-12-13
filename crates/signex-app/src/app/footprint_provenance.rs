//! The provenance of a footprint editor's history (#3067): each step's
//! stamp, the footprints each applied step added, changed and removed, and
//! the file put back to a revision (#3894).

use std::sync::Arc;

use signex_engine::{
    AppliedStep, ObjectChanges, ObjectRef, RevisionDropped, RevisionPoint, StampedStep, StepMark,
    StepProvenance, StepStamp, revision_point_of,
};

use super::documents::{FootprintDocument, FootprintHistorySnapshot};

impl StampedStep for FootprintHistorySnapshot {
    fn stamp(&self) -> &StepStamp {
        &self.stamp
    }

    fn stamp_mut(&mut self) -> &mut StepStamp {
        &mut self.stamp
    }
}

impl FootprintDocument {
    /// Give `provenance` to every step recorded after `mark` that has none
    /// yet. Returns how many took it.
    pub(crate) fn stamp_steps_after(
        &mut self,
        mark: StepMark,
        provenance: &Arc<StepProvenance>,
    ) -> usize {
        signex_engine::stamp_history_after(&mut self.draft.history, mark, provenance)
    }

    /// The applied steps whose last application left a revision after
    /// `since`, oldest first, each with the footprints it added, changed and
    /// removed and a renamed file as a `setting`.
    pub(crate) fn applied_steps_since(&self, since: u64) -> Vec<AppliedStep> {
        signex_engine::applied_steps(&self.draft.history, since, |step, next| {
            let after = next.map_or(&self.draft.file, |next| &next.file);
            let mut changes = ObjectChanges::default();
            signex_engine::diff_by_key(
                "footprint",
                &step.file.footprints,
                &after.footprints,
                |footprint| footprint.uuid,
                &mut changes,
            );
            if step.file.display_name != after.display_name {
                changes
                    .changed
                    .push(ObjectRef::new("setting", "display_name"));
            }
            changes
        })
    }

    /// Put the file back to the state it held at `revision` (#3894), as one
    /// undo step. `Ok(false)` when it still holds it. See
    /// `docs/PROVENANCE.md`, "Restoring a revision".
    pub(crate) fn restore_revision(&mut self, revision: u64) -> Result<bool, RevisionDropped> {
        // A drag's owed solve lands first, as before an undo.
        self.settle_pending_solve();
        let history = &self.draft.history;
        let trimmed = history.position() > history.undo_len();
        let steps = history.undo_steps();
        let target = match revision_point_of(steps, trimmed, revision)? {
            RevisionPoint::Now => return Ok(false),
            RevisionPoint::Before(at) => steps[at].clone(),
        };
        let snap = self.snapshot();
        self.draft.last_edit_key = None;
        self.restore(target);
        self.commit_history(snap);
        self.draft.sync_dirty_to_history();
        crate::library::editor::footprint::sketch_mode::exit::settle_outcome(self);
        Ok(true)
    }
}
