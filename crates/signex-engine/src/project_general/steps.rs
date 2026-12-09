//! The provenance of a project's General history (#3067): each step's stamp,
//! and the settings each applied step changed.

use std::collections::BTreeMap;
use std::sync::Arc;

use signex_types::project::ProjectData;

use super::{GeneralSnapshot, ProjectGeneralHistory};
use crate::provenance::{
    AppliedStep, ObjectChanges, ObjectRef, StampedStep, StepMark, StepProvenance, StepStamp,
    applied_steps, stamp_history_after, step_mark,
};

/// One step of the history: the settings it restores and its stamp.
#[derive(Debug, Clone)]
pub(super) struct GeneralStep {
    pub(super) snapshot: GeneralSnapshot,
    pub(super) stamp: StepStamp,
}

impl GeneralStep {
    pub(super) fn new(snapshot: GeneralSnapshot, stamp: StepStamp) -> Self {
        Self { snapshot, stamp }
    }

    /// A step recorded now over `before`, leaving the settings at `revision`.
    pub(super) fn recorded(before: GeneralSnapshot, revision: u64) -> Self {
        Self::new(before, StepStamp::recorded(revision))
    }
}

/// One recorded step, to be found again after undos and redos (#3715): the
/// marks taken before and after the edit that recorded it, and the
/// history's position once it was recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GeneralStepRef {
    from: StepMark,
    to: StepMark,
    at: usize,
}

impl ProjectGeneralHistory {
    /// The step an edit made since `from` (a [`step_mark`] taken before it)
    /// recorded, as a reference; `None` when it recorded none.
    pub fn step_since(&self, from: StepMark) -> Option<GeneralStepRef> {
        let newest = self.history.undo_steps().last()?;
        newest.stamp.is_after(from).then(|| GeneralStepRef {
            from,
            to: step_mark(),
            at: self.position(),
        })
    }

    /// Whether `step` is applied now: on the undo stack, or pushed off it
    /// by the depth cap. Undone, or undone and its redo cut by a later edit,
    /// it is not.
    pub fn is_applied(&self, step: GeneralStepRef) -> bool {
        let is_it =
            |held: &GeneralStep| held.stamp.is_after(step.from) && !held.stamp.is_after(step.to);
        if self.history.undo_steps().iter().any(is_it) {
            return true;
        }
        if self.history.redo_steps().iter().any(is_it) {
            return false;
        }
        // On neither stack: evicted by the cap once at least `at` steps were
        // dropped, else cut from the redo branch.
        self.position() - self.history.undo_len() >= step.at
    }

    /// Moves whenever an edit, an undo or a redo changes the settings. Comes
    /// from the sheets' revision source, so it orders against them.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// An open run changed the settings again: its step now leaves them at
    /// the current revision.
    pub(super) fn run_moved(&mut self) {
        let revision = self.revision;
        if let Some(step) = self.history.undo_steps_mut().last_mut() {
            step.stamp.moved_to(revision);
        }
    }

    /// Give `provenance` to every step recorded after `mark` that has none
    /// yet. Returns how many took it.
    pub fn stamp_steps_after(&mut self, mark: StepMark, provenance: &Arc<StepProvenance>) -> usize {
        stamp_history_after(&mut self.history, mark, provenance)
    }

    /// The applied steps whose last application left a revision after
    /// `since`, oldest first, each with the settings it changed. `data` is
    /// the project as it is now.
    pub fn applied_steps_since(&self, data: &ProjectData, since: u64) -> Vec<AppliedStep> {
        applied_steps(&self.history, since, |step, next| {
            let after = next.map_or_else(
                || GeneralSnapshot::of_step(data, step.snapshot.rules.is_some()),
                |next| next.snapshot.clone(),
            );
            settings_changes(&step.snapshot, &after)
        })
    }
}

impl StampedStep for GeneralStep {
    fn stamp(&self) -> &StepStamp {
        &self.stamp
    }

    fn stamp_mut(&mut self) -> &mut StepStamp {
        &mut self.stamp
    }
}

/// The settings that differ between two snapshots: each parameter by name,
/// every other field as one setting.
fn settings_changes(before: &GeneralSnapshot, after: &GeneralSnapshot) -> ObjectChanges {
    let mut changes = parameter_changes(&before.parameters, &after.parameters);
    let mut setting = |name: &'static str, differs: bool| {
        if differs {
            changes.changed.push(ObjectRef::new("setting", name));
        }
    };
    setting("description", before.description != after.description);
    setting("annotation", before.annotation != after.annotation);
    setting(
        "schematic_defaults",
        before.schematic_defaults != after.schematic_defaults,
    );
    setting(
        "project_defaults",
        before.project_defaults != after.project_defaults,
    );
    setting("agent_journal", before.agent_journal != after.agent_journal);
    setting("fab_outputs", before.fab_outputs != after.fab_outputs);
    setting(
        "diff_pair_classes",
        before.diff_pair_classes != after.diff_pair_classes,
    );
    setting("sections", before.sections != after.sections);
    // Only a step that holds the rules on both sides can say they changed.
    setting(
        "rules",
        before.rules.is_some() && after.rules.is_some() && before.rules != after.rules,
    );
    changes
}

fn parameter_changes(
    before: &BTreeMap<String, String>,
    after: &BTreeMap<String, String>,
) -> ObjectChanges {
    let mut changes = ObjectChanges::default();
    for (name, value) in after {
        match before.get(name) {
            None => changes.added.push(ObjectRef::new("parameter", name)),
            Some(was) if was != value => changes.changed.push(ObjectRef::new("parameter", name)),
            Some(_) => {}
        }
    }
    for name in before.keys().filter(|name| !after.contains_key(*name)) {
        changes.removed.push(ObjectRef::new("parameter", name));
    }
    changes
}
