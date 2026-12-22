//! The name changes an edit answers with (#4052): a point placement, a wire
//! run and a bus run each report, as data, the nets and buses whose names it
//! changes, judged by the same checks that refuse the edit without
//! `allow_merge`. Rules: `docs/CLI.md`, "Name changes in the answer".

use serde_json::{Map, Value, json};
use signex_net::{NameChange, ProjectNetChange};

use super::project_names::ProjectNames;

/// What an edit's answer says about the names it changes.
#[derive(Debug, Default)]
pub(super) struct NameReport {
    changes: Vec<Value>,
    /// Why the names on other sheets are unknown, when they are.
    unchecked: Option<String>,
}

impl NameReport {
    /// The report of an edit whose changes on the edited sheet are `sheet`
    /// and on the project `project`. Where the project judges, its verdict
    /// is the only one for net names; bus names are judged on the sheet.
    pub(super) fn of(sheet: &[NameChange], project: &ProjectNames) -> Self {
        let judged = matches!(project, ProjectNames::Judged(_));
        let mut changes: Vec<Value> = (sheet.iter())
            .filter(|change| change.bus || !judged)
            .map(sheet_change)
            .collect();
        if let ProjectNames::Judged(list) = project {
            let merged = list.iter().filter(|change| change.needs_allow_merge);
            changes.extend(merged.map(project_change));
        }
        Self {
            changes,
            unchecked: project.unknown().map(str::to_string),
        }
    }

    /// Put `name_changes` in `answer`, and `names_unchecked` when the names
    /// on other sheets could not be read.
    pub(super) fn add_to(self, answer: &mut Map<String, Value>) {
        answer.insert("name_changes".into(), Value::Array(self.changes));
        if let Some(reason) = self.unchecked {
            answer.insert("names_unchecked".into(), Value::String(reason));
        }
    }

    /// The answer of a point placement: `dry_run` and the report.
    pub(super) fn answer(self, dry_run: bool) -> Value {
        let mut answer = Map::new();
        answer.insert("dry_run".into(), Value::Bool(dry_run));
        self.add_to(&mut answer);
        Value::Object(answer)
    }
}

/// One change on the edited sheet: a net or a bus run.
fn sheet_change(change: &NameChange) -> Value {
    let kind = if change.bus { "bus" } else { "net" };
    json!({"kind": kind, "before": change.before, "after": change.after})
}

/// One net of the project, a name from another sheet counting.
fn project_change(change: &ProjectNetChange) -> Value {
    json!({"kind": "net", "before": change.before, "after": change.names})
}
