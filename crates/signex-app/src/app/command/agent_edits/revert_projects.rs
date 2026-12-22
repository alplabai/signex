//! `revert` of a group that also holds a project's net-class or rules step
//! (#4078). The group's documents name the project file after its sheets
//! and boards; the project's checks run with theirs, before anything moves:
//! the group is the newest step of its net-class and rules histories,
//! neither has a step to redo, the person is not typing into the project's
//! net classes or rules, and each sheet's pick marker of the class step is
//! the newest step of that sheet. Taking back runs after the documents
//! (which can fail): the pick markers, the class steps, then the rules
//! steps, none of which can. Rules: `docs/AGENT_EDITS.md`, "Net classes and
//! design rules".

use std::path::{Path, PathBuf};

use signex_engine::UndoGroupId;

use super::apply::file_name;
use crate::app::core::undo_groups::UndoGroupSheets;
use crate::app::project_busy::project_busy_refusal;
use crate::app::{ProjectId, Signex};

/// The loaded project whose project file is `path`.
pub(super) fn project_at(app: &Signex, path: &Path) -> Option<ProjectId> {
    (app.document_state.projects.iter())
        .find(|project| project.path == path)
        .map(|project| project.id)
}

/// The record of `group`, when it names a project's net-class or rules
/// history.
fn project_record(app: &Signex, group: UndoGroupId) -> Option<&UndoGroupSheets> {
    (app.document_state.undo_groups.get(&group)).filter(|record| record.has_project_members())
}

/// The sheets holding a pick marker of `group`'s class step that are not
/// among `members`: taking the group back takes their marker off, so
/// `revert` asks them as it asks a member sheet.
pub(super) fn pick_sheets_outside(
    app: &Signex,
    group: UndoGroupId,
    members: &[PathBuf],
) -> Vec<PathBuf> {
    let record = app.document_state.undo_groups.get(&group);
    let picks = record.map_or(&[][..], |record| record.pick_sheets.as_slice());
    (picks.iter())
        .filter(|sheet| !members.contains(sheet))
        .cloned()
        .collect()
}

/// Why `what` (a form of `revert` that takes steps back as a new step) is
/// refused for `group`: it holds a project's net-class or rules step, which
/// only a revert of the group while it is the newest step takes back.
pub(super) fn older_form_refusal(app: &Signex, group: UndoGroupId, what: &str) -> Option<String> {
    let record = project_record(app, group)?;
    let files: Vec<String> = (record.projects().into_iter())
        .filter_map(|id| Some(file_name(&app.document_state.project_by_id(id)?.path)))
        .collect();
    Some(format!(
        "group {} also changed the net classes or design rules of {}, which {what} does not take back: revert the group alone while it is the newest step; nothing was changed",
        group.get(),
        files.join(", ")
    ))
}

/// Why `group` cannot be taken back on the project at `path` right now, or
/// `None` when it can.
pub(super) fn project_blocked_on(app: &Signex, path: &Path, group: UndoGroupId) -> Option<String> {
    let name = file_name(path);
    let Some(id) = project_at(app, path) else {
        return Some(format!("{name} is not loaded"));
    };
    let record = project_record(app, group)
        .filter(|record| record.classes.contains(&id) || record.rules.contains(&id));
    let Some(record) = record else {
        return Some(format!(
            "group {} holds no step of the net classes or design rules of {name}; nothing was changed",
            group.get()
        ));
    };
    let docs = &app.document_state;
    if record.classes.contains(&id) {
        let history = docs.net_class_history.get(&id);
        let on_top = history.is_some_and(|h| h.next_undo_group() == Some(group));
        if !on_top {
            let held = history.is_some_and(|h| h.holds_group(group));
            return Some(history_refusal(held, group, &name, "net classes"));
        }
        if history.is_some_and(|h| h.can_redo()) {
            return Some(redo_refusal(group, &name, "net classes"));
        }
    }
    if record.rules.contains(&id) {
        let history = docs.rules_history.get(&id);
        let on_top = history.is_some_and(|h| h.next_undo_group() == Some(group));
        if !on_top {
            let held = history.is_some_and(|h| h.holds_group(group));
            return Some(history_refusal(held, group, &name, "design rules"));
        }
        if history.is_some_and(|h| h.can_redo()) {
            return Some(redo_refusal(group, &name, "design rules"));
        }
    }
    // The one decision a command client's net-class edit asks too (#4180).
    if let Some(busy) = app.person_busy_on_project(id) {
        return Some(project_busy_refusal(busy, &name));
    }
    stale_pick_on(app, record, id, group)
}

fn history_refusal(held: bool, group: UndoGroupId, name: &str, what: &str) -> String {
    if held {
        format!(
            "group {} is not the newest step of the {what} of {name}: a later step sits on top; nothing was changed",
            group.get()
        )
    } else {
        format!(
            "group {} is no longer in the {what} history of {name} (reverted, undone or trimmed); nothing was changed",
            group.get()
        )
    }
}

fn redo_refusal(group: UndoGroupId, name: &str, what: &str) -> String {
    format!(
        "the {what} of {name} have a step the person undid and can redo, which would bring group {} back; nothing was changed",
        group.get()
    )
}

/// Why a pick marker of `group`'s class step in project `id` is not the
/// newest step of its sheet, or `None`.
fn stale_pick_on(
    app: &Signex,
    record: &UndoGroupSheets,
    id: ProjectId,
    group: UndoGroupId,
) -> Option<String> {
    if !record.classes.contains(&id) {
        return None;
    }
    let history = app.document_state.net_class_history.get(&id)?;
    let steps = history.group_step_ids(group);
    record.pick_sheets.iter().find_map(|sheet| {
        let engine = app.document_state.engines.get(sheet)?;
        if !engine.holds_class_pick(id.raw(), &steps) {
            return None;
        }
        let top = engine.next_class_pick(true);
        let on_top = top.is_some_and(|m| m.project == id.raw() && steps.contains(&m.step));
        (!on_top).then(|| {
            format!(
                "group {} picked a net class on {}, and a later step sits on top there; nothing was changed",
                group.get(),
                file_name(sheet)
            )
        })
    })
}

/// Take back `group`'s project parts as `record` names them, after its
/// documents: each pick marker on top of its sheet, each class step, then
/// each rules step, none of which can fail once checked. The sheets whose
/// marker went, for their refresh.
pub(super) fn take_back_projects(
    app: &mut Signex,
    group: UndoGroupId,
    record: &UndoGroupSheets,
) -> Vec<PathBuf> {
    let mut sheets = Vec::new();
    for id in &record.classes {
        let steps = (app.document_state.net_class_history.get(id))
            .map(|history| history.group_step_ids(group))
            .unwrap_or_default();
        for sheet in &record.pick_sheets {
            if (app.document_state).discard_class_pick_on(sheet, *id, &steps) {
                sheets.push(sheet.clone());
            }
        }
        if let Some(before) = app.document_state.take_back_class_group(*id, group) {
            app.resync_net_class_panel(*id, &before);
        }
    }
    for id in &record.rules {
        take_back_rules(app, *id, group);
    }
    sheets
}

/// Every rules step of `group` on top of project `id`'s history.
fn take_back_rules(app: &mut Signex, id: ProjectId, group: UndoGroupId) {
    loop {
        let Some(current) = app.rule_state_of(id) else {
            return;
        };
        let restored = (app.document_state).take_back_rules_of_group(id, group, current);
        let Some(restored) = restored else {
            return;
        };
        // Not recorded, so no lease is asked: `revert` asked it.
        if let Err(why) = app.replace_rule_state_of(id, restored, false) {
            crate::diagnostics::log_warning(format!(
                "A revert could not put back the design rules: {why}"
            ));
            return;
        }
    }
}
