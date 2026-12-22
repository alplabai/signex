//! The nets each step of a sheet joined, split or renamed, in
//! `query_provenance` (#4074): computed by the netlist from the sheet before
//! and after the step, only when the query runs. A step that touched no
//! object of the netlist costs no netlist build. Rules: `docs/PROVENANCE.md`,
//! "Net changes".

use std::path::Path;

use serde_json::{Value, json};
use signex_net::NetlistChanges;

use crate::app::Signex;

/// Add `nets` to each step of `steps` (the answer's list for the sheet at
/// `path`, since `since`) that changed a net; a step that changed none gets
/// no `nets`.
pub(super) fn add_net_changes(app: &Signex, path: &Path, since: u64, steps: &mut Value) {
    let Some(engine) = app.document_state.engines.get(path) else {
        return;
    };
    let Some(list) = steps.as_array_mut() else {
        return;
    };
    for around in engine.net_steps_since(since) {
        let changes = signex_net::sheet_net_changes(&around.before, &around.after);
        if changes.is_empty() {
            continue;
        }
        let step = (list.iter_mut())
            .find(|step| step["history"] == "sheet" && step["revision"] == around.revision);
        if let Some(step) = step {
            step["nets"] = nets_json(&changes);
        }
    }
}

fn nets_json(changes: &NetlistChanges) -> Value {
    let joined: Vec<Value> = (changes.joined.iter())
        .map(|join| json!({"into": join.into, "from": join.from}))
        .collect();
    let split: Vec<Value> = (changes.split.iter())
        .map(|split| json!({"from": split.from, "into": split.into}))
        .collect();
    let renamed: Vec<Value> = (changes.renamed.iter())
        .map(|rename| json!({"from": rename.from, "to": rename.to}))
        .collect();
    json!({"joined": joined, "split": split, "renamed": renamed})
}

#[cfg(test)]
#[path = "provenance_nets_tests.rs"]
mod tests;
