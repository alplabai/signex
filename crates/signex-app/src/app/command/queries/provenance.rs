//! `query_provenance` (#3067): the applied undo steps of a document since a
//! revision, each with the catalog command that made it, its operands, where
//! it came from and the objects it added, changed and removed. Every undo
//! history the app keeps answers: a sheet, a board (and the working copy of
//! its open sketch), a symbol or footprint file, a block diagram, a component
//! row, and a project's General, rule and net-class histories as one
//! timeline. Reads the histories only. A sheet's step also names the nets it
//! joined, split or renamed (#4074, `provenance_nets`). The rules are in
//! `docs/PROVENANCE.md`.

use serde_json::{Map, Value, json};
use signex_engine::{AppliedStep, ObjectRef};

use super::{Answer, text_operand};
use crate::app::Signex;
use crate::app::command::CommandArgs;
use crate::app::core::project_id::ProjectId;
use crate::app::document::DocumentKey;

/// One history's applied steps, named as the answer names the history.
type Listed = (&'static str, Vec<AppliedStep>);

/// The document's revision now, its histories' applied steps, and, for a
/// board in sketch mode, every applied step of the sketch's working copy.
type Provenance = (u64, Vec<Listed>, Option<Vec<AppliedStep>>);

impl Signex {
    pub(super) fn query_provenance(&self, args: &CommandArgs) -> Answer {
        query_provenance(self, args)
    }

    /// The revision the newest applied step of the document held under `key`
    /// left, when one is newer than `since`; `None` when none is or the
    /// document is not held. `restore_revisions`'s `expect_revisions` reads
    /// it for a document with no revision of its own (#3931).
    pub(in crate::app::command) fn newest_step_since(
        &self,
        key: &DocumentKey,
        since: u64,
    ) -> Option<u64> {
        newest_step_since(self, key, since)
    }

    /// See [`Provenance`]; `since` filters every history but the sketch's.
    fn provenance_of(&self, key: &DocumentKey, since: u64) -> Result<Provenance, String> {
        provenance_of(self, key, since)
    }

    /// A project's revision and its steps since `since`. The revision is
    /// the newest any of its histories left the project at: `since` it,
    /// nothing is listed until a new step.
    fn project_answer(&self, id: ProjectId, since: u64) -> Result<(u64, Vec<Listed>), String> {
        project_answer(self, id, since)
    }

    /// A project's General, rule and net-class steps since `since`.
    fn project_provenance(&self, id: ProjectId, since: u64) -> Result<Vec<Listed>, String> {
        project_provenance(self, id, since)
    }
}

fn query_provenance(app: &Signex, args: &CommandArgs) -> Answer {
    let entry = app.document_operand(args)?;
    let since = match text_operand(args, "since") {
        None => 0,
        Some(text) => text
            .trim()
            .parse::<u64>()
            .map_err(|_| format!("`since` is a revision number, not `{text}`"))?,
    };
    let Some(key) = &entry.key else {
        return Err(format!(
            "{} is not loaded, so it has no undo history",
            entry.name
        ));
    };
    let (revision, listed, sketch) = app.provenance_of(key, since)?;
    let mut answer = json!({
        "document": entry.to_json(),
        "revision": revision,
        "since": since,
        "steps": steps_json(listed),
    });
    if let Some(sketch) = sketch {
        answer["sketch_steps"] = steps_json(vec![("board_sketch", sketch)]);
    }
    // #4132: the step an `apply_edits` call made lists the call's edits.
    if let DocumentKey::Schematic(path) = key {
        super::provenance_sub_steps::add_sub_steps(app, path, since, &mut answer["steps"]);
        // #4074: the nets each step joined, split or renamed.
        super::provenance_nets::add_net_changes(app, path, since, &mut answer["steps"]);
    }
    if let DocumentKey::Pcb(path) = key
        && let Some(engine) = app.document_state.board_engine(path)
    {
        add_board_rows(&engine.applied_rows_since(since), &mut answer["steps"]);
    }
    Ok(answer)
}

/// #4166: each board row names the undo label and group it carries. The
/// board's rows are listed in the order `rows` holds them (revisions never
/// fall along the undo stack, and the sort keeps ties in order), so the
/// n-th `board` row is the n-th of `rows`; a command folded into its
/// group's step keeps its own label.
fn add_board_rows(rows: &[signex_engine::pcb::BoardStepRow], steps: &mut Value) {
    let Some(list) = steps.as_array_mut() else {
        return;
    };
    let board = list.iter_mut().filter(|step| step["history"] == "board");
    for (step, row) in board.zip(rows) {
        if let Some(label) = &row.label {
            step["label"] = json!(label);
        }
        if let Some(group) = row.group {
            step["group"] = json!(group.get());
        }
    }
}

fn newest_step_since(app: &Signex, key: &DocumentKey, since: u64) -> Option<u64> {
    let (_, listed, _) = app.provenance_of(key, since).ok()?;
    (listed.iter())
        .flat_map(|(_, steps)| steps.iter().map(|step| step.revision))
        .max()
}

fn provenance_of(app: &Signex, key: &DocumentKey, since: u64) -> Result<Provenance, String> {
    let docs = &app.document_state;
    // A history with no document revision of its own dates its steps
    // from the revision source; "now" is its newest value.
    let now = signex_engine::latest_revision();
    Ok(match key {
        DocumentKey::Schematic(path) => {
            let engine = docs.engines.get(path).ok_or("the sheet is not loaded")?;
            let steps = engine.applied_steps_since(since);
            (engine.revision(), vec![("sheet", steps)], None)
        }
        DocumentKey::Pcb(path) => {
            let engine = docs.board_engine(path).ok_or("the board is not loaded")?;
            let sketch = app
                .interaction_state
                .board_sketch
                .as_ref()
                .filter(|session| session.board_path == *path)
                .map(|session| session.editor.applied_steps_since(0));
            let steps = engine.applied_steps_since(since);
            (engine.revision(), vec![("board", steps)], sketch)
        }
        DocumentKey::Symbol(path) => {
            let editor = docs
                .symbol_editors
                .get(path)
                .ok_or("the symbol file is not loaded")?;
            (
                now,
                vec![("symbol", editor.applied_steps_since(since))],
                None,
            )
        }
        DocumentKey::Footprint(path) => {
            let editor = docs
                .footprint_editors
                .get(path)
                .ok_or("the footprint file is not loaded")?;
            let steps = editor.applied_steps_since(since);
            (now, vec![("footprint", steps)], None)
        }
        DocumentKey::BlockDiagram(path) => {
            let editor =
                (docs.block_diagrams.editors.get(path)).ok_or("the block diagram is not loaded")?;
            let steps = editor.applied_steps_since(since);
            (now, vec![("block_diagram", steps)], None)
        }
        DocumentKey::Row(address) => {
            let draft = app
                .document_state
                .row_drafts
                .get(address)
                .ok_or("the component row is not open")?;
            let steps = draft.history.applied_steps_since(&draft.row, since);
            (now, vec![("component_row", steps)], None)
        }
        DocumentKey::Project(id) => {
            let (revision, listed) = app.project_answer(*id, since)?;
            (revision, listed, None)
        }
    })
}

fn project_answer(app: &Signex, id: ProjectId, since: u64) -> Result<(u64, Vec<Listed>), String> {
    let all = app.project_provenance(id, 0)?;
    let general = app
        .document_state
        .general_history
        .get(&id)
        .map_or(0, |history| history.revision());
    let revision = all
        .iter()
        .flat_map(|(_, steps)| steps.iter().map(|step| step.revision))
        .fold(general, u64::max);
    let listed = all
        .into_iter()
        .map(|(history, steps)| {
            let later: Vec<AppliedStep> =
                steps.into_iter().filter(|s| s.revision > since).collect();
            (history, later)
        })
        .collect();
    Ok((revision, listed))
}

fn project_provenance(app: &Signex, id: ProjectId, since: u64) -> Result<Vec<Listed>, String> {
    let docs = &app.document_state;
    let project = docs.project_by_id(id).ok_or("the project is not loaded")?;
    let mut listed = Vec::new();
    if let Some(history) = docs.general_history.get(&id) {
        listed.push(("general", history.applied_steps_since(&project.data, since)));
    }
    if let (Some(history), Some(now)) = (docs.rules_history.get(&id), app.rule_state_of(id)) {
        listed.push(("rules", history.applied_steps_since(&now, since)));
    }
    if let Some(history) = docs.net_class_history.get(&id) {
        let classes = &project.data.net_classes;
        listed.push(("net_classes", history.applied_steps_since(classes, since)));
    }
    Ok(listed)
}

/// The steps of every history, oldest first by the revision each left; a
/// project's histories share one revision source, so they interleave as
/// they were made.
fn steps_json(listed: Vec<Listed>) -> Value {
    let mut steps: Vec<(&'static str, AppliedStep)> = listed
        .into_iter()
        .flat_map(|(history, steps)| steps.into_iter().map(move |step| (history, step)))
        .collect();
    steps.sort_by_key(|(_, step)| step.revision);
    Value::Array(
        steps
            .iter()
            .map(|(history, step)| step_json(history, step))
            .collect(),
    )
}

fn step_json(history: &str, step: &AppliedStep) -> Value {
    let provenance = step.provenance.as_deref();
    let operands: Map<String, Value> = provenance
        .map(|p| {
            p.operands
                .iter()
                .map(|(name, value)| (name.clone(), Value::String(value.clone())))
                .collect()
        })
        .unwrap_or_default();
    // A step no request made came from the window: a gesture or a panel.
    let origin = provenance.map_or(signex_engine::StepOrigin::Window, |p| p.origin);
    json!({
        "history": history,
        "revision": step.revision,
        "command": provenance.map(|p| p.command.as_str()),
        "operands": operands,
        "origin": origin.key(),
        // The name the socket client gave (#3894): tells two clients apart.
        "client": provenance.and_then(|p| p.client.as_deref()),
        // The rule admission let its request go on by (ADR-0008 D7).
        "rule": provenance.map(|p| p.rule),
        "added": objects(&step.changes.added),
        "changed": objects(&step.changes.changed),
        "removed": objects(&step.changes.removed),
    })
}

fn objects(list: &[ObjectRef]) -> Vec<Value> {
    list.iter()
        .map(|object| json!({ "kind": object.kind, "id": object.id }))
        .collect()
}

#[cfg(test)]
#[path = "provenance_tests.rs"]
mod tests;
