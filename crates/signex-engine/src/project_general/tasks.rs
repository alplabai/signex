//! The To-Do panel's edits (#3505, mockup row 225): add a task, edit its
//! text, check it off or open it again, delete it. Each is one step on the
//! project's General history; the checks that refuse one live in
//! `signex-types`.

use signex_types::project::{ProjectData, TaskProblem, TaskTarget};

/// One edit of the project's To-Do list. A task is named by its id.
#[derive(Debug, Clone, PartialEq)]
pub enum ProjectTaskCommand {
    /// Add an open task after the others; the list gives it the id one
    /// above the highest in use.
    Add {
        text: String,
        target: Option<TaskTarget>,
    },
    SetText {
        id: u64,
        text: String,
    },
    SetDone {
        id: u64,
        done: bool,
    },
    Remove {
        id: u64,
    },
}

impl ProjectTaskCommand {
    /// Apply to `data`. A refused edit changes nothing.
    pub fn apply(&self, data: &mut ProjectData) -> Result<(), TaskProblem> {
        match self {
            Self::Add { text, target } => data.add_task(text, target.clone()).map(|_| ()),
            Self::SetText { id, text } => data.set_task_text(*id, text),
            Self::SetDone { id, done } => data.set_task_done(*id, *done),
            Self::Remove { id } => data.delete_task(*id),
        }
    }
}
