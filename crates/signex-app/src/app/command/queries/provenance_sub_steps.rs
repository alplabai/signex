//! The edits of an `apply_edits` call in `query_provenance` (#4132): the
//! sheet step the call made lists them as its `sub_steps`, and each object
//! the step touched names the edit that touched it first.

use std::path::Path;

use serde_json::{Value, json};
use signex_engine::{ObjectRef, SubStep, UndoGroupId};

use crate::app::Signex;
use crate::app::state::CallSteps;

/// Add `group` and `sub_steps` to each step of `steps` (the answer's list
/// for the sheet at `path`, since `since`) that an `apply_edits` call made,
/// and a `step_id` to each object it lists.
pub(super) fn add_sub_steps(app: &Signex, path: &Path, since: u64, steps: &mut Value) {
    let Some(engine) = app.document_state.engines.get(path) else {
        return;
    };
    let groups = engine.applied_groups_since(since);
    let Some(list) = steps.as_array_mut() else {
        return;
    };
    for step in list.iter_mut().filter(|step| step["history"] == "sheet") {
        let revision = step["revision"].as_u64();
        let group = (groups.iter())
            .find(|(at, _)| Some(*at) == revision)
            .and_then(|(_, group)| *group);
        let Some(group) = group else {
            continue;
        };
        if let Some(call) = app.document_state.agent_edits.sub_steps.get(&group) {
            annotate(step, call, group, path);
        }
    }
}

fn annotate(step: &mut Value, call: &CallSteps, group: UndoGroupId, path: &Path) {
    for list in ["added", "changed", "removed"] {
        let Some(objects) = step[list].as_array_mut() else {
            continue;
        };
        for object in objects {
            let id = object["id"].as_str().unwrap_or_default().to_string();
            if let Some(by) = first_to_touch(call, path, &id) {
                object["step_id"] = json!(by.step_id(group));
            }
        }
    }
    let subs: Vec<Value> = (call.steps.iter())
        .map(|sub| sub_step_json(sub, group, path))
        .collect();
    step["group"] = json!(group.get());
    step["sub_steps"] = Value::Array(subs);
}

/// The first edit of the call that touched the object `id` on `path`.
fn first_to_touch<'c>(call: &'c CallSteps, path: &Path, id: &str) -> Option<&'c SubStep> {
    call.steps.iter().find(|step| {
        step.on(path).is_some_and(|part| {
            let changes = &part.changes;
            let all = (changes.added.iter())
                .chain(&changes.changed)
                .chain(&changes.removed);
            all.map(|object| object.id.as_str())
                .any(|touched| touched == id)
        })
    })
}

fn ids(list: &[ObjectRef]) -> Vec<&str> {
    list.iter().map(|object| object.id.as_str()).collect()
}

/// One edit as a step's `sub_steps` lists it: its objects on `path`.
fn sub_step_json(step: &SubStep, group: UndoGroupId, path: &Path) -> Value {
    let changes = step.on(path).map(|part| &part.changes);
    let (added, changed, removed) = changes.map_or_else(
        || (Vec::new(), Vec::new(), Vec::new()),
        |c| (ids(&c.added), ids(&c.changed), ids(&c.removed)),
    );
    json!({
        "index": step.index,
        "step_id": step.step_id(group),
        "command": step.command,
        "added": added,
        "changed": changed,
        "removed": removed,
    })
}
