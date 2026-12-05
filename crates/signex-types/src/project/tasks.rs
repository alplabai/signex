//! The project's To-Do list (#3505, mockup row 225): tasks for the design
//! work, each with its text, a done flag and an optional link to one object
//! of a sheet or the board. Stored under the `tasks` key of the `.snxprj`
//! and read from the project's key bag on demand, so keys a newer build
//! wrote on a task or its link are kept through every edit. A project with
//! no task has no key and keeps its lower token, byte for byte; one with a
//! task writes `snxprj/1.7` ([`super::SNXPRJ_FORMAT_TASKS`]). Rules:
//! `docs/FORMAT_VERSIONS.md` and `docs/architecture/snxprj-format.md`.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use super::{ProjectData, UnknownJson};

/// The `.snxprj` key of the To-Do list.
pub const TASKS_KEY: &str = "tasks";

/// The longest task text, in characters.
pub const MAX_TASK_CHARS: usize = 500;

fn is_false(value: &bool) -> bool {
    !*value
}

/// The object a task points at: an object of one of the project's sheets
/// or of its board, named by its uuid, which moves and renames never change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskTarget {
    /// The sheet or board, relative to the project folder with `/`
    /// separators (`power.snxsch`, `board.snxpcb`).
    pub document: String,
    /// The object's uuid in that document.
    pub object: Uuid,
    /// What the object was called when it was linked (a designator, a
    /// label's text), for the jump link; `None` when it had no name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Keys written by a newer build that this one does not know.
    #[serde(default, flatten, skip_serializing_if = "UnknownJson::is_empty")]
    pub unknown: UnknownJson,
}

/// One task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectTask {
    /// Unique within the list, one above the highest in use when the task
    /// was added; an edit names the task by it. A repeated id is replaced
    /// when the list is read ([`ProjectData::project_tasks`]).
    pub id: u64,
    pub text: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub done: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<TaskTarget>,
    /// Keys written by a newer build that this one does not know.
    #[serde(default, flatten, skip_serializing_if = "UnknownJson::is_empty")]
    pub unknown: UnknownJson,
}

/// Why a task edit was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskProblem {
    /// The stored list cannot be read by this build: it is kept as written
    /// and nothing is edited over it.
    Unreadable,
    /// A task needs text.
    EmptyText,
    /// The text is longer than [`MAX_TASK_CHARS`].
    TooLong,
    /// No task has this id.
    UnknownTask(u64),
    /// The list could not be stored (it did not encode).
    NotStored(String),
    /// The project file may not change now (another program holds it); the
    /// reason as the app worded it.
    Held(String),
}

impl std::fmt::Display for TaskProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unreadable => f.write_str(
                "the project's To-Do list cannot be read by this version; it is kept as written",
            ),
            Self::EmptyText => f.write_str("a task needs text"),
            Self::TooLong => write!(f, "a task is at most {MAX_TASK_CHARS} characters"),
            Self::UnknownTask(id) => write!(f, "the To-Do list has no task {id}"),
            Self::NotStored(why) => write!(f, "the To-Do list was not stored: {why}"),
            Self::Held(reason) => f.write_str(reason),
        }
    }
}

impl std::error::Error for TaskProblem {}

/// `text` trimmed and checked.
fn task_text(text: &str) -> Result<String, TaskProblem> {
    let text = text.trim();
    if text.is_empty() {
        return Err(TaskProblem::EmptyText);
    }
    if text.chars().count() > MAX_TASK_CHARS {
        return Err(TaskProblem::TooLong);
    }
    Ok(text.to_string())
}

/// The id a new task takes when `used` are in use: one above the highest,
/// or, when that would pass `u64::MAX`, the lowest id from 1 not in use.
fn next_task_id(used: &BTreeSet<u64>) -> u64 {
    match used.last() {
        None => 1,
        Some(&max) => max
            .checked_add(1)
            .unwrap_or_else(|| (1..).find(|id| !used.contains(id)).unwrap_or(0)),
    }
}

/// Give every task after the first that repeats an id a free one, in list
/// order, so each row names one task (a merged `.snxprj` can repeat ids).
/// The same list always gets the same ids.
fn renumber_repeated_ids(tasks: &mut [ProjectTask]) {
    let mut used: BTreeSet<u64> = tasks.iter().map(|task| task.id).collect();
    let mut seen = BTreeSet::new();
    for task in tasks {
        if !seen.insert(task.id) {
            task.id = next_task_id(&used);
            used.insert(task.id);
            seen.insert(task.id);
        }
    }
}

impl ProjectData {
    /// The project's tasks in list order; empty when it has none. A task
    /// that repeats an earlier task's id is given a free one, so an edit
    /// names one task. Refused when the stored value cannot be read by this
    /// build.
    pub fn project_tasks(&self) -> Result<Vec<ProjectTask>, TaskProblem> {
        let Some(raw) = self.unknown.get(TASKS_KEY) else {
            return Ok(Vec::new());
        };
        let mut tasks: Vec<ProjectTask> =
            serde_json::from_value(raw.clone()).map_err(|_| TaskProblem::Unreadable)?;
        renumber_repeated_ids(&mut tasks);
        Ok(tasks)
    }

    /// The project stores a To-Do list, readable or not: it is written as
    /// `snxprj/1.7`.
    pub fn holds_tasks(&self) -> bool {
        self.unknown.get(TASKS_KEY).is_some()
    }

    /// The list's stored value, for an undo snapshot.
    pub fn tasks_value(&self) -> Option<&Value> {
        self.unknown.get(TASKS_KEY)
    }

    /// Put a value taken by [`Self::tasks_value`] back.
    pub fn restore_tasks_value(&mut self, value: Option<Value>) {
        match value {
            Some(value) => self.unknown.insert(TASKS_KEY.into(), value),
            None => self.unknown.remove(TASKS_KEY),
        }
    }

    /// Add an open task after the others; returns its id. Ids come from the
    /// list, not from a clock or a random source, so adding is IO-free and
    /// the same edit gives the same file.
    pub fn add_task(&mut self, text: &str, target: Option<TaskTarget>) -> Result<u64, TaskProblem> {
        let text = task_text(text)?;
        let mut tasks = self.project_tasks()?;
        let id = next_task_id(&tasks.iter().map(|task| task.id).collect());
        tasks.push(ProjectTask {
            id,
            text,
            done: false,
            target,
            unknown: UnknownJson::default(),
        });
        self.store_tasks(&tasks)?;
        Ok(id)
    }

    /// Replace a task's text.
    pub fn set_task_text(&mut self, id: u64, text: &str) -> Result<(), TaskProblem> {
        let text = task_text(text)?;
        self.edit_task(id, |task| task.text = text)
    }

    /// Check a task off, or open it again.
    pub fn set_task_done(&mut self, id: u64, done: bool) -> Result<(), TaskProblem> {
        self.edit_task(id, |task| task.done = done)
    }

    /// Delete a task. The last one gone, the key goes too, so the project
    /// writes its lower token again.
    pub fn delete_task(&mut self, id: u64) -> Result<(), TaskProblem> {
        let mut tasks = self.project_tasks()?;
        let before = tasks.len();
        tasks.retain(|task| task.id != id);
        if tasks.len() == before {
            return Err(TaskProblem::UnknownTask(id));
        }
        self.store_tasks(&tasks)
    }

    fn edit_task(
        &mut self,
        id: u64,
        edit: impl FnOnce(&mut ProjectTask),
    ) -> Result<(), TaskProblem> {
        let mut tasks = self.project_tasks()?;
        let task = tasks
            .iter_mut()
            .find(|task| task.id == id)
            .ok_or(TaskProblem::UnknownTask(id))?;
        edit(task);
        self.store_tasks(&tasks)
    }

    /// Store `tasks` in place of the list held; an empty list removes the
    /// key.
    fn store_tasks(&mut self, tasks: &[ProjectTask]) -> Result<(), TaskProblem> {
        if tasks.is_empty() {
            self.unknown.remove(TASKS_KEY);
            return Ok(());
        }
        let value = serde_json::to_value(tasks)
            .map_err(|error| TaskProblem::NotStored(error.to_string()))?;
        self.unknown.insert(TASKS_KEY.into(), value);
        Ok(())
    }
}
