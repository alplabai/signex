//! `revert document=.. group=N edits=[..] [with_dependents=true]` (#4132):
//! take back chosen edits of one `apply_edits` call as one new step, the
//! rest of the call kept. A later edit of the call that uses what a chosen
//! edit made is refused by name, or taken back too with `with_dependents`.
//! The call's own step is never popped. See `docs/AGENT_EDITS.md`, "Edits
//! within a call".

use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::json;
use signex_engine::sub_steps::{users_of, with_dependents};
use signex_engine::{StepRevertRefusal, SubStep, SubStepSheet, UndoGroupId};
use signex_types::schematic::SchematicSheet;

use super::apply::file_name;
use super::land::{land_sheets, revision_now};
use super::revert::cover_refusal;
use super::revert_older::{add_landed_sheets, new_step_blocked, step_refusal_text};
use crate::app::{Signex, UndoGroupKind};

use super::super::operand_handlers::refused;
use super::super::{CommandArgs, CommandOutcome, OperandValue, Ran};

/// A refusal: with the name a client can match on (`code` on the reply
/// line), or without one.
enum Refusal {
    Named(&'static str, String),
    Plain(String),
}

fn answer_refusal(app: &mut Signex, refusal: Refusal) -> Ran {
    match refusal {
        Refusal::Named(code, reason) => {
            app.document_state.note_refusal_code(code);
            refused(reason)
        }
        Refusal::Plain(reason) => refused(reason),
    }
}

pub(super) fn revert_edits(
    app: &mut Signex,
    args: &CommandArgs,
    path: &Path,
    groups: &[UndoGroupId],
    list: &str,
) -> Ran {
    let with = matches!(
        args.operand("with_dependents"),
        Some(OperandValue::Bool(true))
    );
    let chosen = chosen_edits(app, groups, list, with).and_then(|(group, listed)| {
        let members = call_members(app, group);
        // No sheet to name: the plan is empty too, and refused as such.
        let refusal = (!members.is_empty())
            .then(|| cover_refusal(app, args, path, group, &members))
            .flatten();
        match refusal {
            Some(reason) => Err(Refusal::Plain(reason)),
            None => Ok((group, listed)),
        }
    });
    match chosen {
        Ok((group, listed)) => take_back(app, path, group, &listed),
        Err(refusal) => answer_refusal(app, refusal),
    }
}

/// The sheets of `group`'s call, the one set the request is checked against
/// and the plan is drawn from: those its cross-sheet record holds, then every
/// sheet one of its edits changed. A one-sheet call is on the sheet its edits
/// changed, never on the sheet the request names.
fn call_members(app: &Signex, group: UndoGroupId) -> Vec<PathBuf> {
    let mut members = match app.document_state.undo_groups.get(&group) {
        Some(record) if record.kind == UndoGroupKind::AgentEdit => record.live.clone(),
        _ => Vec::new(),
    };
    let Some(call) = app.document_state.agent_edits.sub_steps.get(&group) else {
        return members;
    };
    for (sheet, _) in call.steps.iter().flat_map(|step| &step.sheets) {
        if !members.contains(sheet) {
            members.push(sheet.clone());
        }
    }
    members
}

/// The group `groups` names and the edits of it to take back, by index, in
/// call order: those `list` names, and with `with` every edit that uses one.
fn chosen_edits(
    app: &Signex,
    groups: &[UndoGroupId],
    list: &str,
    with: bool,
) -> Result<(UndoGroupId, Vec<usize>), Refusal> {
    let &[group] = groups else {
        return Err(Refusal::Named(
            "edits_need_a_group",
            "`edits` takes back edits of one call: give `group` one group, not a list; nothing was changed".to_string(),
        ));
    };
    let state = &app.document_state.agent_edits;
    if !state.labels.contains_key(&group) {
        return Err(Refusal::Plain(format!(
            "group {} is not a step a command client made in this session; only those can be reverted",
            group.get()
        )));
    }
    let ids = parse_step_ids(list).map_err(Refusal::Plain)?;
    let reverted = reverted_edits(app, group);
    let open = |step: &&SubStep| !reverted.iter().any(|(index, _)| *index == step.index);
    let steps: Vec<&SubStep> = (state.sub_steps.get(&group))
        .map(|call| call.steps.iter().filter(open).collect())
        .unwrap_or_default();
    let listed = listed_indexes(app, group, &ids, &reverted)?;
    if with {
        return Ok((group, with_dependents(&steps, &listed)));
    }
    for &index in &listed {
        let users = users_of(&steps, index, &listed);
        if !users.is_empty() {
            let name = |index: usize| format!("{}.{index}", group.get());
            let list: Vec<String> = users.into_iter().map(name).collect();
            return Err(Refusal::Named(
                "edit_has_dependents",
                format!(
                    "Edit {} made or changed objects that later edits in this group use: {}. Revert those edits too, or pass with_dependents.",
                    name(index),
                    list.join(", ")
                ),
            ));
        }
    }
    Ok((group, listed))
}

/// The step ids `list` names: a JSON list of the `step_id`s `apply_edits`
/// answered.
fn parse_step_ids(list: &str) -> Result<Vec<String>, String> {
    let ids: Vec<String> = serde_json::from_str(list).map_err(|_| {
        "`edits` must be a list of the `step_id`s `apply_edits` answered in `edit_steps`"
            .to_string()
    })?;
    if ids.is_empty() {
        return Err("`edits` names no edit; nothing was changed".to_string());
    }
    Ok(ids)
}

/// The index of each edit of `group` that `ids` names, in call order;
/// refused by name for an id given twice, an id not of the group, or an
/// edit `reverted` says is taken back.
fn listed_indexes(
    app: &Signex,
    group: UndoGroupId,
    ids: &[String],
    reverted: &[(usize, UndoGroupId)],
) -> Result<Vec<usize>, Refusal> {
    let all = app.document_state.agent_edits.sub_steps.get(&group);
    let all: Vec<&SubStep> = all
        .map(|call| call.steps.iter().collect())
        .unwrap_or_default();
    let mut listed = Vec::with_capacity(ids.len());
    for (at, id) in ids.iter().enumerate() {
        if ids[..at].contains(id) {
            return Err(Refusal::Named(
                "edit_listed_twice",
                format!("`edits` names edit {id} twice; nothing was changed"),
            ));
        }
        let Some(step) = all.iter().find(|step| step.step_id(group) == *id) else {
            return Err(Refusal::Named(
                "unknown_edit",
                format!(
                    "edit {id} is not an edit of group {}: name a `step_id` from the `edit_steps` its `apply_edits` answered; nothing was changed",
                    group.get()
                ),
            ));
        };
        if let Some((_, by)) = reverted.iter().find(|(index, _)| *index == step.index) {
            return Err(Refusal::Named(
                "edit_already_reverted",
                format!(
                    "edit {id} was already taken back by step {}; revert or undo that step to bring it back; nothing was changed",
                    by.get()
                ),
            ));
        }
        listed.push(step.index);
    }
    listed.sort_unstable();
    Ok(listed)
}

/// The edits of `group` a partial revert took back that are still taken
/// back: the step that did it is still applied on a sheet (the person's
/// undo of it brings them back).
fn reverted_edits(app: &Signex, group: UndoGroupId) -> Vec<(usize, UndoGroupId)> {
    let Some(call) = app.document_state.agent_edits.sub_steps.get(&group) else {
        return Vec::new();
    };
    let engines = &app.document_state.engines;
    (call.reverted.iter())
        .filter(|(_, step)| engines.values().any(|engine| engine.has_undo_group(*step)))
        .copied()
        .collect()
}

/// Every sheet the edits `listed` of `group` touched, each with its
/// sub-steps in call order.
fn sheets_of(
    app: &Signex,
    group: UndoGroupId,
    listed: &[usize],
) -> Vec<(PathBuf, Vec<SubStepSheet>)> {
    let mut plan: Vec<(PathBuf, Vec<SubStepSheet>)> = Vec::new();
    let Some(call) = app.document_state.agent_edits.sub_steps.get(&group) else {
        return plan;
    };
    for step in call.steps.iter().filter(|s| listed.contains(&s.index)) {
        for (path, part) in &step.sheets {
            match plan.iter_mut().find(|(sheet, _)| sheet == path) {
                Some((_, parts)) => parts.push(part.clone()),
                None => plan.push((path.clone(), vec![part.clone()])),
            }
        }
    }
    plan
}

/// Each sheet of `plan` with its sub-steps taken back, or why not. Every
/// sheet is judged before any is touched. The plan is drawn from the
/// call's sub-steps, which [`call_members`] holds every sheet of, so each
/// is one the request was checked against.
fn judged(
    app: &Signex,
    group: UndoGroupId,
    ids: &[String],
    plan: &[(PathBuf, Vec<SubStepSheet>)],
) -> Result<Vec<(PathBuf, SchematicSheet)>, Refusal> {
    if plan.is_empty() {
        return Err(Refusal::Plain(format!(
            "edits {} changed no sheet, so there is nothing to take back; nothing was changed",
            ids.join(", ")
        )));
    }
    let mut sheets = Vec::with_capacity(plan.len());
    for (path, parts) in plan {
        if let Some(reason) = new_step_blocked(app, path) {
            return Err(Refusal::Plain(reason));
        }
        let Some(engine) = app.document_state.engines.get(path) else {
            return Err(Refusal::Plain(format!("{} is not loaded", file_name(path))));
        };
        let parts: Vec<&SubStepSheet> = parts.iter().collect();
        let sheet = engine
            .sheet_without_sub_steps(group, &parts)
            .map_err(|refusal| sub_step_refusal(path, group, ids, refusal))?;
        sheets.push((path.clone(), sheet));
    }
    Ok(sheets)
}

/// How the engine's refusal to take the edits `ids` of `group` back on the
/// sheet at `path` reads: a settings change by name, the rest as for a step.
fn sub_step_refusal(
    path: &Path,
    group: UndoGroupId,
    ids: &[String],
    refusal: StepRevertRefusal,
) -> Refusal {
    let name = file_name(path);
    match refusal {
        StepRevertRefusal::SheetSettings => Refusal::Named(
            "edit_changed_sheet_settings",
            format!(
                "edits {} changed the settings of {name} (net colours, variables, ...), not only its objects, so they cannot be taken back on their own; revert the whole group {}; nothing was changed",
                ids.join(", "),
                group.get()
            ),
        ),
        other => Refusal::Plain(step_refusal_text(&name, group, other, "on its own")),
    }
}

/// Take the edits `listed` of `group` back as one new step on every sheet
/// they touched, and say which.
fn take_back(app: &mut Signex, path: &Path, group: UndoGroupId, listed: &[usize]) -> Ran {
    let ids: Vec<String> = (listed.iter())
        .map(|index| format!("{}.{index}", group.get()))
        .collect();
    let plan = sheets_of(app, group, listed);
    let sheets = match judged(app, group, &ids, &plan) {
        Ok(sheets) => sheets,
        Err(refusal) => return answer_refusal(app, refusal),
    };
    // A take-back is an undo of part of the step: each sheet's lease is asked.
    let members: Vec<PathBuf> = sheets.iter().map(|(member, _)| member.clone()).collect();
    if let Some(reason) = app.refuse_if_any_leased(&members, crate::extension::EditKind::Undo) {
        return refused(reason);
    }
    let label = app.document_state.agent_edits.labels.get(&group).cloned();
    let label = super::step_label::revert_of_edits(&ids.join(", "), &label.unwrap_or_default());
    let (step, revisions) = match land_sheets(app, sheets, label) {
        Ok(landed) => landed,
        Err(reason) => return refused(reason),
    };
    app.document_state.mark_edits_reverted(group, listed, step);
    let revision = revision_now(app, path);
    let mut answer = json!({
        "reverted": ids,
        "group": group.get(),
        "step": step.get(),
        "revision": revision,
    });
    add_landed_sheets(&mut answer, path, &revisions);
    (CommandOutcome::Answered(answer), Task::none())
}
