//! The sub-steps an `apply_edits` line carries (#4132): each edit of the
//! call's group, with the objects it touched on the line's sheet.

use std::path::Path;

use signex_engine::ObjectRef;

use super::entry::JournalSubStep;
use crate::app::Signex;

/// The edits of the group the command just made, each with the objects it
/// touched on the sheet at `path`; none for a command that made no group of
/// edits.
pub(super) fn sub_steps_on(app: &Signex, path: Option<&Path>) -> Vec<JournalSubStep> {
    let edits = &app.document_state.agent_edits;
    let (Some(group), Some(path)) = (edits.last_group, path) else {
        return Vec::new();
    };
    let Some(call) = edits.sub_steps.get(&group) else {
        return Vec::new();
    };
    (call.steps.iter())
        .map(|step| {
            let changes = (step.on(path))
                .map(|part| part.changes.clone())
                .unwrap_or_default();
            JournalSubStep {
                index: step.index,
                step_id: step.step_id(group),
                command: step.command.clone(),
                added: ids(&changes.added),
                changed: ids(&changes.changed),
                removed: ids(&changes.removed),
            }
        })
        .collect()
}

fn ids(list: &[ObjectRef]) -> Vec<String> {
    list.iter().map(|object| object.id.clone()).collect()
}
