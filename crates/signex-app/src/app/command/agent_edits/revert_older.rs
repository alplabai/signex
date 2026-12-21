//! `revert ... allow_older=true` (#3895): take back an agent's step that is
//! no longer the newest, when no later step touches an object it touched.
//! The take-back is one new step on every sheet of the group, so the person
//! can undo it; a later step that depends on it is named in the refusal.
//! Several groups are taken back together the same way (#3918,
//! `revert_several.rs`). See `docs/AGENT_EDITS.md`, "Reverting an older
//! step".

use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::{Value, json};
use signex_engine::{BlockingStep, StepRevertRefusal, UndoGroupId};
use signex_types::schematic::SchematicSheet;

use super::apply::file_name;
use super::land::{land_sheets, revision_now};
use crate::app::Signex;

use super::super::operand_handlers::refused;
use super::super::{CommandOutcome, Ran};

/// How a refusal names the later step that blocks: its revision, the
/// command and group that made it, and the first objects both touch.
fn blocking_text(step: &BlockingStep) -> String {
    let by = match (&step.command, step.group) {
        (Some(command), Some(group)) => format!("`{command}`, group {}", group.get()),
        (Some(command), None) => format!("`{command}`"),
        (None, Some(group)) => format!("group {}", group.get()),
        (None, None) => "made in the window".to_string(),
    };
    let objects: Vec<String> = (step.shared.iter().take(3))
        .map(|object| format!("{} {}", object.kind, object.id))
        .collect();
    let more = step.shared.len().saturating_sub(objects.len());
    let more = if more > 0 {
        format!(" and {more} more")
    } else {
        String::new()
    };
    format!(
        "the step at revision {} ({by}) touches {}{more}",
        step.revision,
        objects.join(", ")
    )
}

/// The sheet at `path` with every group of `groups` taken back together
/// (#3918), or why not: the checks a newest-step revert makes (loaded,
/// nothing to redo, the person not busy), then the engine's own (no later
/// step outside `groups` depends on one, only objects).
fn taken_back(app: &Signex, path: &Path, groups: &[UndoGroupId]) -> Result<SchematicSheet, String> {
    if let Some(reason) = new_step_blocked(app, path) {
        return Err(reason);
    }
    let name = file_name(path);
    let Some(engine) = app.document_state.engines.get(path) else {
        return Err(format!("{name} is not loaded"));
    };
    // A list is judged only against the later steps left out of it (#3918).
    let alone = if groups.len() > 1 {
        "with the groups listed"
    } else {
        "on its own"
    };
    engine
        .sheet_without_steps(groups)
        .map_err(|(group, refusal)| step_refusal_text(&name, group, refusal, alone))
}

/// Why the sheet at `path` cannot take a new step now, or `None`: it is not
/// loaded, it has a step to redo, or the person is busy on it.
pub(super) fn new_step_blocked(app: &Signex, path: &Path) -> Option<String> {
    let name = file_name(path);
    let Some(engine) = app.document_state.engines.get(path) else {
        return Some(format!("{name} is not loaded"));
    };
    // A new step drops the redo stack, and with it what the person undid.
    if engine.can_redo() {
        return Some(format!(
            "{name} has a step the person undid and can redo, which a new step would drop; nothing was changed"
        ));
    }
    app.person_busy_on(path).map(str::to_string)
}

/// How a refusal of the engine to take `group` back on the sheet `name`
/// reads; `alone` says what it was judged with.
pub(super) fn step_refusal_text(
    name: &str,
    group: UndoGroupId,
    refusal: StepRevertRefusal,
    alone: &str,
) -> String {
    let group = group.get();
    match refusal {
        StepRevertRefusal::NotInHistory => format!(
            "group {group} is no longer in the history of {name} (reverted, undone or trimmed); nothing was changed"
        ),
        StepRevertRefusal::Split => format!(
            "group {group} is more than one step on {name}, so it cannot be taken back on its own; nothing was changed"
        ),
        StepRevertRefusal::DependedOn(step) => format!(
            "group {group} cannot be taken back {alone} on {name}: a later step sits on top that depends on it, {}; nothing was changed",
            blocking_text(&step)
        ),
        StepRevertRefusal::SheetSettings => format!(
            "group {group} changed the settings of {name}, not only its objects, so it cannot be taken back on its own; nothing was changed"
        ),
    }
}

/// Take back `group` (labelled `label`) on every one of `members`, the call's
/// own sheet `path` among them, as one new step.
pub(super) fn revert_older(
    app: &mut Signex,
    path: &Path,
    group: UndoGroupId,
    members: &[PathBuf],
    label: &str,
) -> Ran {
    let plan: Vec<(PathBuf, Vec<UndoGroupId>)> = (members.iter())
        .map(|member| (member.clone(), vec![group]))
        .collect();
    let label = super::step_label::revert_of(label);
    take_back_as_new_step(app, path, &plan, label, ("group", json!(group.get())))
}

/// Take back, on each sheet of `plan`, its groups together, as one new step
/// labelled `label` on all of them; the answer names what was taken back
/// under `named`. Every sheet is judged before any is touched.
pub(super) fn take_back_as_new_step(
    app: &mut Signex,
    path: &Path,
    plan: &[(PathBuf, Vec<UndoGroupId>)],
    label: String,
    named: (&str, Value),
) -> Ran {
    let mut sheets: Vec<(PathBuf, SchematicSheet)> = Vec::new();
    for (member, groups) in plan {
        match taken_back(app, member, groups) {
            Ok(sheet) => sheets.push((member.clone(), sheet)),
            Err(reason) => return refused(reason),
        }
    }
    // A take-back is an undo of the agent's step: each sheet's lease is asked.
    let members: Vec<PathBuf> = plan.iter().map(|(member, _)| member.clone()).collect();
    if let Some(reason) = app.refuse_if_any_leased(&members, crate::extension::EditKind::Undo) {
        return refused(reason);
    }
    // A sheet the take-back leaves as it is (a change and its undoing taken
    // back together) gets no step and keeps its revision.
    let engines = &app.document_state.engines;
    sheets.retain(|(member, sheet)| (engines.get(member)).is_none_or(|e| !e.holds_sheet(sheet)));
    let (step, revisions) = match land_sheets(app, sheets, label) {
        Ok(landed) => landed,
        Err(reason) => return refused(reason),
    };
    let revision = revision_now(app, path);
    let mut answer = json!({
        "reverted": true,
        "step": step.get(),
        "revision": revision,
    });
    if let Some(object) = answer.as_object_mut() {
        object.insert(named.0.to_string(), named.1);
    }
    add_landed_sheets(&mut answer, path, &revisions);
    (CommandOutcome::Answered(answer), Task::none())
}

/// A take-back that landed on a sheet other than the call's own, `path`,
/// lists each sheet it landed on with the revision it left, under `sheets`.
pub(super) fn add_landed_sheets(answer: &mut Value, path: &Path, revisions: &[(PathBuf, u64)]) {
    if revisions.iter().any(|(member, _)| member != path)
        && let Some(object) = answer.as_object_mut()
    {
        let sheets: Vec<Value> = (revisions.iter())
            .map(|(member, revision)| {
                json!({"document": file_name(member), "path": member.display().to_string(), "revision": revision})
            })
            .collect();
        object.insert("sheets".to_string(), Value::Array(sheets));
    }
}
