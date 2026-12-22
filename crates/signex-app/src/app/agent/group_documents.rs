//! #4167: an edit's answer that names its undo `group` also names
//! `group_documents`, the path of every sheet and board whose history holds
//! a step of that group, in the form `revert` takes in `document` and
//! `documents`. `changed` keeps its meaning, so a document that was unsaved
//! before is named in `group_documents` even where `changed` leaves it out.
//! A joined command (#4166) names the documents of the whole group. A group
//! with steps in a project's net-class or rules history names that project
//! file too, after its sheets and boards (#4078).

use serde_json::{Map, Value};
use signex_engine::UndoGroupId;

use super::Status;
use crate::app::Signex;
use crate::app::command::RequestOutcome;

impl Signex {
    /// [`RequestOutcome::into_channel_verdict`], with the documents of the
    /// group the edit landed in.
    pub(crate) fn channel_verdict(
        &self,
        outcome: RequestOutcome,
    ) -> (Status, Option<String>, Option<Value>) {
        channel_verdict(self, outcome)
    }

    /// Add `group_documents` to `answer` when its `group` is `group`. An
    /// answer naming another group (a revert names the one it took back)
    /// or none gains nothing.
    pub(crate) fn name_group_documents(&self, group: UndoGroupId, answer: &mut Map<String, Value>) {
        name_group_documents(self, group, answer)
    }
}

fn channel_verdict(
    app: &Signex,
    outcome: RequestOutcome,
) -> (Status, Option<String>, Option<Value>) {
    let group = outcome.undo_group();
    let (status, reason, mut data) = outcome.into_channel_verdict();
    if let (Some(group), Some(Value::Object(answer))) = (group, data.as_mut()) {
        name_group_documents(app, group, answer);
    }
    (status, reason, data)
}

fn name_group_documents(app: &Signex, group: UndoGroupId, answer: &mut Map<String, Value>) {
    if answer.get("group") != Some(&Value::from(group.get())) {
        return;
    }
    let documents: Vec<Value> = (app.document_state.group_documents(group).iter())
        .map(|path| Value::from(path.display().to_string()))
        .collect();
    if !documents.is_empty() {
        answer.insert("group_documents".to_string(), Value::Array(documents));
    }
}
