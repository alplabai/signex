//! What the To-Do panel shows (#3505, mockup row 225), built in `update`
//! from the project in view, its open documents and the panel's state, so
//! `panels/todo/` only draws it.

use std::path::PathBuf;

use signex_types::project::TaskTarget;

use super::link::{document_name, is_project_board};
use crate::app::Signex;
use crate::app::state::ProjectId;

/// The two groups of tasks, in the order the panel shows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TodoGroup {
    Open,
    Done,
}

/// Whether there is a list to show.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TodoStatus {
    /// No project is in view.
    #[default]
    NoProject,
    /// The project's list was written by a newer build: kept, not shown.
    Unreadable,
    Ready,
}

/// A task's link as the panel words it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoLink {
    /// What the object was called when it was linked; `None` shows the
    /// generic name.
    pub object: Option<String>,
    /// The sheet's or board's file name without its extension.
    pub document: String,
    pub on_board: bool,
    /// The object is no longer in the design.
    pub is_gone: bool,
}

/// One task's row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoRow {
    pub id: u64,
    pub text: String,
    pub done: bool,
    pub link: Option<TodoLink>,
    pub hovered: bool,
    /// The text being typed while the row is edited.
    pub editing: Option<String>,
}

/// The panel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TodoView {
    pub status: TodoStatus,
    pub draft: String,
    /// One object of the project is selected, so a new task can link to it.
    pub can_link: bool,
    pub open: Vec<TodoRow>,
    pub done: Vec<TodoRow>,
    pub open_folded: bool,
    pub done_folded: bool,
}

impl TodoView {
    pub fn is_empty(&self) -> bool {
        self.open.is_empty() && self.done.is_empty()
    }
}

/// What a built view depends on; the view is built again only when it
/// changes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TodoKey {
    project: Option<ProjectId>,
    tasks: Option<serde_json::Value>,
    /// Every open sheet's and board's revision: an object can come and go.
    revisions: Vec<(PathBuf, u64)>,
    link: Option<TaskTarget>,
    draft: String,
    editing: Option<super::TodoEdit>,
    hovered: Option<u64>,
    folded: Vec<TodoGroup>,
}

impl Signex {
    pub(super) fn todo_key(&self) -> TodoKey {
        let docs = &self.document_state;
        let project = self.todo_project();
        let tasks = project
            .and_then(|id| docs.project_by_id(id))
            .and_then(|p| p.data.tasks_value().cloned());
        let mut revisions: Vec<(PathBuf, u64)> = docs
            .engines
            .iter()
            .map(|(path, engine)| (path.clone(), engine.revision()))
            .chain(docs.pcb_revisions.iter().map(|(p, r)| (p.clone(), *r)))
            .collect();
        revisions.sort();
        let state = &self.ui_state.todo;
        TodoKey {
            project,
            tasks,
            revisions,
            link: self.todo_selection_target(),
            draft: state.draft.clone(),
            editing: state.editing.clone(),
            hovered: state.hovered,
            folded: state.folded.iter().copied().collect(),
        }
    }

    pub(super) fn todo_view(&self, key: &TodoKey) -> TodoView {
        let state = &self.ui_state.todo;
        let mut view = TodoView {
            draft: state.draft.clone(),
            can_link: key.link.is_some(),
            open_folded: state.folded.contains(&TodoGroup::Open),
            done_folded: state.folded.contains(&TodoGroup::Done),
            ..TodoView::default()
        };
        let Some(project) = key
            .project
            .and_then(|id| self.document_state.project_by_id(id))
        else {
            return view;
        };
        let Ok(tasks) = project.data.project_tasks() else {
            view.status = TodoStatus::Unreadable;
            return view;
        };
        view.status = TodoStatus::Ready;
        for task in tasks {
            let link = task.target.as_ref().map(|target| TodoLink {
                object: target.label.clone(),
                document: document_name(&target.document),
                on_board: is_project_board(project, &target.document),
                is_gone: self.is_todo_target_gone(project, target),
            });
            // Another project's open edit never shows on this list (#3551).
            let editing = state
                .editing
                .as_ref()
                .filter(|edit| edit.project == project.id && edit.id == task.id)
                .map(|edit| edit.text.clone());
            let row = TodoRow {
                id: task.id,
                text: task.text,
                done: task.done,
                link,
                hovered: state.hovered == Some(task.id),
                editing,
            };
            if row.done {
                view.done.push(row);
            } else {
                view.open.push(row);
            }
        }
        view
    }
}
