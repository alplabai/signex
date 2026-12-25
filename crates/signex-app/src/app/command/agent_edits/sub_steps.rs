//! Each edit of an `apply_edits` call recorded as a sub-step of the call's
//! one undo step (#4132), and the `edit_steps` list of its answer. The call
//! still lands as one transaction; this only keeps what each edit changed.
//! See `docs/AGENT_EDITS.md`, "Edits within a call".

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_engine::{ObjectChanges, ObjectRef, SubStep, SubStepSheet, UndoGroupId};
use signex_types::schematic::SchematicSheet;

use super::apply::file_name;
use crate::app::Signex;

/// Each sheet of the running call as the last edit left it, by revision,
/// and the edits recorded so far.
#[derive(Default)]
pub(super) struct Recorder {
    seen: HashMap<PathBuf, (u64, SchematicSheet)>,
    pub(super) steps: Vec<SubStep>,
}

impl Recorder {
    /// Keep every sheet of `sheets` as it is before the first edit.
    pub(super) fn start(app: &Signex, sheets: &[PathBuf]) -> Self {
        let mut recorder = Self::default();
        for path in sheets {
            if let Some(engine) = app.document_state.engines.get(path) {
                let kept = (engine.revision(), engine.document().clone());
                recorder.seen.insert(path.clone(), kept);
            }
        }
        recorder
    }

    /// Record the edit at `index` (`command`): what it changed on each sheet
    /// of the call, a sheet an edit brought in included. A sheet whose
    /// revision did not move is not compared.
    pub(super) fn after_edit(
        &mut self,
        app: &Signex,
        sheets: &[PathBuf],
        index: usize,
        command: &str,
    ) {
        let joined = &app.document_state.agent_edits.joined;
        let joined = joined.iter().map(|sheet| sheet.path.clone());
        let paths: Vec<PathBuf> = sheets.iter().cloned().chain(joined).collect();
        let mut changed = Vec::new();
        for path in paths {
            let Some(engine) = app.document_state.engines.get(&path) else {
                continue;
            };
            let revision = engine.revision();
            // A sheet that joined during this edit is compared with the state
            // its transaction began at.
            let before = match self.seen.get(&path) {
                Some((seen, _)) if *seen == revision => continue,
                Some((_, sheet)) => Some(sheet),
                None => engine.transaction_start(),
            };
            let Some(before) = before else {
                continue;
            };
            let part = SubStepSheet::between(before, engine.document());
            self.seen
                .insert(path.clone(), (revision, engine.document().clone()));
            if !part.is_empty() {
                changed.push((path, part));
            }
        }
        self.steps.push(SubStep {
            index,
            command: command.to_string(),
            sheets: changed,
        });
    }
}

/// Keep `steps`, the edits of the call that landed as `group`, for a
/// partial revert and the provenance query.
pub(super) fn keep_sub_steps(app: &mut Signex, group: UndoGroupId, steps: Vec<SubStep>) {
    app.document_state.keep_call_steps(group, steps);
}

fn ids(list: &[ObjectRef]) -> Vec<&str> {
    list.iter().map(|object| object.id.as_str()).collect()
}

/// `changes` as the answer lists them: object ids.
fn objects_json(changes: &ObjectChanges) -> Value {
    json!({
        "added": ids(&changes.added),
        "changed": ids(&changes.changed),
        "removed": ids(&changes.removed),
    })
}

/// One edit as the answer lists it: its index and step id, the objects it
/// touched on the call's sheet, and those on any other sheet under `sheets`
/// (a sheet where it changed only settings is not listed there).
fn edit_step_json(step: &SubStep, group: UndoGroupId, call_path: &Path) -> Value {
    let own = step.on(call_path).map(|part| &part.changes);
    let mut entry = objects_json(own.unwrap_or(&ObjectChanges::default()));
    entry["index"] = json!(step.index);
    entry["step_id"] = json!(step.step_id(group));
    let others: Vec<Value> = (step.sheets.iter())
        .filter(|(path, part)| path != call_path && !part.changes.is_empty())
        .map(|(path, part)| {
            let mut sheet = objects_json(&part.changes);
            sheet["document"] = json!(file_name(path));
            sheet["path"] = json!(path.display().to_string());
            sheet
        })
        .collect();
    if !others.is_empty() {
        entry["sheets"] = Value::Array(others);
    }
    entry
}

/// The `edit_steps` list of the answer, one entry per edit, by index.
pub(super) fn edit_steps_json(steps: &[SubStep], group: UndoGroupId, call_path: &Path) -> Value {
    Value::Array(
        (steps.iter())
            .map(|step| edit_step_json(step, group, call_path))
            .collect(),
    )
}
