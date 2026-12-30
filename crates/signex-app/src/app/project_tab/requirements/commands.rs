//! `project_run_requirements` (#2339) runs the tab's checks. The commands
//! that edit the list are planned by the core
//! (`state/commands/project_requirements.rs`). Shapes: `docs/PROJECT_TAB.md`,
//! "Commands".

use iced::Task;
use serde_json::{Value, json};

use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::state::ProjectId;
use crate::app::state::commands::project_requirements::requirements_block;
use crate::app::{Message, Signex};

/// `project_run_requirements {document}`: Run checks in the project's tab.
/// The results land in the tab; `check_requirements` answers with them.
pub(crate) fn project_run_requirements(
    app: &mut Signex,
    args: &CommandArgs,
) -> (CommandOutcome, Task<Message>) {
    match app.rules_project_named(args) {
        Ok(id) => (CommandOutcome::Ran, app.run_requirements_in_tab(id)),
        Err(reason) => (CommandOutcome::disabled(reason), Task::none()),
    }
}

impl Signex {
    /// The requirements of project `id` as stored, and why an entry cannot
    /// be read.
    pub(crate) fn project_requirements_json(&self, id: ProjectId) -> Value {
        let docs = &self.document_state;
        docs.project_by_id(id)
            .map_or_else(|| json!({}), |project| requirements_block(docs, project))
    }
}
