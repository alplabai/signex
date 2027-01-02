//! The To-Do panel in the app (#3505, mockup row 225): the tasks of the
//! project in view, stored in its `.snxprj` (`ProjectData::project_tasks`).
//! Add, edit, check off and delete each go through the project's General
//! history as one undo step and mark the `.snxprj` dirty; nothing is
//! written until the project is saved. A task can be linked to the one
//! object selected on a sheet or the board; pressing its link opens that
//! document with the object selected (`link`). The view is `panels/todo/`;
//! rules: `docs/USER_GUIDE.md`, "To-Do panel".

mod link;
mod view_model;

#[cfg(test)]
mod project_tests;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock};

use iced::Task;
use signex_engine::ProjectTaskCommand;
use signex_i18n::{ids, t};
use signex_types::project::{MAX_TASK_CHARS, TaskProblem};
use uuid::Uuid;

pub use view_model::{TodoGroup, TodoLink, TodoRow, TodoStatus, TodoView};

use crate::app::sheet_in_view::project_of_sheet_in_view;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};
use crate::panels::PanelKind;

/// The text box of the task being edited.
pub static TODO_EDIT_INPUT_ID: LazyLock<iced::widget::Id> =
    LazyLock::new(|| iced::widget::Id::new("signex.todo_edit"));

/// What happened in the To-Do panel. A task is named by its id in the
/// project's list.
#[derive(Debug, Clone)]
pub enum TodoMsg {
    /// The new task's text was typed.
    DraftChanged(String),
    /// Enter in the new task's field: add it, unlinked.
    AddSubmitted,
    /// The link button: add the typed task linked to the selection.
    AddLinkedPressed,
    DoneToggled {
        id: u64,
        done: bool,
    },
    /// A task's text was pressed: it opens for editing.
    EditStarted(u64),
    EditChanged(String),
    /// Enter in the edited task: its text is stored.
    EditSubmitted,
    Deleted(u64),
    RowEntered(u64),
    RowExited(u64),
    /// A group heading was pressed: it folds, or unfolds.
    GroupToggled(TodoGroup),
    /// A task's link was pressed: go to its object.
    TargetClicked(u64),
}

/// A task open for editing. Its project is kept with it: ids are per
/// project, so the text is stored in that project's task only (#3551).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoEdit {
    pub project: ProjectId,
    pub id: u64,
    /// The text as typed.
    pub text: String,
}

/// The panel's state in the Model.
#[derive(Debug, Clone, Default)]
pub struct TodoPanelState {
    /// The new task's text.
    pub draft: String,
    /// The task being edited. Its box shows only while its project is the
    /// one in view; it is dropped when the panel or its project closes.
    pub editing: Option<TodoEdit>,
    pub hovered: Option<u64>,
    pub folded: BTreeSet<TodoGroup>,
    /// A link to a board object whose board is being opened: shown once it
    /// is the board in view.
    pub pending_board: Option<(PathBuf, Uuid)>,
    /// What the panel's view was last built from.
    pub(crate) built_from: Option<view_model::TodoKey>,
}

impl Signex {
    /// The project whose tasks the panel shows: the one owning the
    /// document in view, else the active project.
    pub(crate) fn todo_project(&self) -> Option<ProjectId> {
        project_of_sheet_in_view(self).map(|p| p.id)
    }

    pub(crate) fn handle_todo_message(&mut self, msg: TodoMsg) -> Task<Message> {
        let state = &mut self.ui_state.todo;
        match msg {
            TodoMsg::DraftChanged(text) => state.draft = text,
            TodoMsg::AddSubmitted => self.add_todo(false),
            TodoMsg::AddLinkedPressed => self.add_todo(true),
            TodoMsg::DoneToggled { id, done } => {
                self.edit_todo(&ProjectTaskCommand::SetDone { id, done });
            }
            TodoMsg::EditStarted(id) => return self.start_todo_edit(id),
            TodoMsg::EditChanged(text) => {
                if let Some(edit) = state.editing.as_mut() {
                    edit.text = text;
                }
            }
            TodoMsg::EditSubmitted => self.submit_todo_edit(),
            TodoMsg::Deleted(id) => {
                if self.edit_todo(&ProjectTaskCommand::Remove { id }) {
                    if self.todo_edit_in_view().is_some_and(|edit| edit.id == id) {
                        self.ui_state.todo.editing = None;
                    }
                    let state = &mut self.ui_state.todo;
                    if state.hovered == Some(id) {
                        state.hovered = None;
                    }
                }
            }
            TodoMsg::RowEntered(id) => state.hovered = Some(id),
            TodoMsg::RowExited(id) => {
                if state.hovered == Some(id) {
                    state.hovered = None;
                }
            }
            TodoMsg::GroupToggled(group) => {
                if !state.folded.remove(&group) {
                    state.folded.insert(group);
                }
            }
            TodoMsg::TargetClicked(id) => return self.go_to_todo_target(id),
        }
        Task::none()
    }

    /// Add the typed task, linked to the selection when `linked`. The field
    /// empties once it is stored and keeps the text when it is refused.
    fn add_todo(&mut self, linked: bool) {
        let target = if linked {
            match self.todo_selection_target() {
                Some(target) => Some(target),
                None => {
                    let line = t!(self.ui_state.i18n, ids::PANELS_TODO_LINK_NONE);
                    crate::diagnostics::log_info(line.into_string());
                    return;
                }
            }
        } else {
            None
        };
        let command = ProjectTaskCommand::Add {
            text: self.ui_state.todo.draft.clone(),
            target,
        };
        if self.edit_todo(&command) {
            self.ui_state.todo.draft.clear();
        }
    }

    /// Open task `id` of the project in view for editing with its stored
    /// text.
    fn start_todo_edit(&mut self, id: u64) -> Task<Message> {
        let Some(project) = self.todo_project() else {
            return Task::none();
        };
        let text = self
            .document_state
            .project_by_id(project)
            .and_then(|p| p.data.project_tasks().ok())
            .and_then(|tasks| tasks.into_iter().find(|task| task.id == id))
            .map(|task| task.text);
        let Some(text) = text else {
            return Task::none();
        };
        self.ui_state.todo.editing = Some(TodoEdit { project, id, text });
        iced::widget::operation::focus(TODO_EDIT_INPUT_ID.clone())
    }

    /// The task open for editing, when its project is the one in view (its
    /// box is shown).
    pub(crate) fn todo_edit_in_view(&self) -> Option<&TodoEdit> {
        let edit = self.ui_state.todo.editing.as_ref()?;
        (Some(edit.project) == self.todo_project()).then_some(edit)
    }

    /// Store the edited text in the project the edit was opened in, never
    /// the one in view (#3551); a refused text keeps the box open. A project
    /// closed since is said in Messages and the edit is dropped.
    fn submit_todo_edit(&mut self) {
        let Some(edit) = self.ui_state.todo.editing.clone() else {
            return;
        };
        if self.document_state.project_by_id(edit.project).is_none() {
            self.ui_state.todo.editing = None;
            let line = t!(self.ui_state.i18n, ids::PANELS_TODO_REFUSED_PROJECT_CLOSED);
            crate::diagnostics::log_warning(line.into_string());
            return;
        }
        let command = ProjectTaskCommand::SetText {
            id: edit.id,
            text: edit.text,
        };
        if self.edit_project_todo(edit.project, &command) {
            self.ui_state.todo.editing = None;
        }
    }

    /// Esc in an edited task puts its text back. Whether a box was open: an
    /// edit whose box is not shown (another project is in view, or the
    /// panel sits behind another dock tab) leaves Esc to the canvas.
    pub(crate) fn cancel_todo_edit(&mut self) -> bool {
        if self.todo_edit_in_view().is_none() || !self.is_panel_shown(PanelKind::Todo) {
            return false;
        }
        self.ui_state.todo.editing.take().is_some()
    }

    /// Store the task being edited, as Enter does, when its box is shown in
    /// the main window's dock, before a full-window surface hides it
    /// (#4039). `false` when the text was refused: the box keeps it and the
    /// reason is in Messages.
    pub(crate) fn settle_todo_edit(&mut self) -> bool {
        settle_todo_edit(self)
    }

    /// Apply `command` to the project in view and say a refusal in the
    /// Messages panel. Whether the edit went through (changed or not).
    fn edit_todo(&mut self, command: &ProjectTaskCommand) -> bool {
        let Some(project) = self.todo_project() else {
            return false;
        };
        self.edit_project_todo(project, command)
    }

    /// Apply `command` to `project` and say a refusal in the Messages
    /// panel. Whether the edit went through (changed or not).
    fn edit_project_todo(&mut self, project: ProjectId, command: &ProjectTaskCommand) -> bool {
        match self.apply_project_task(project, command) {
            Ok(_) => true,
            Err(problem) => {
                let i18n = Arc::clone(&self.ui_state.i18n);
                // Every refusal is worded here, never by its English
                // `Display` (#3549 item 13).
                let line = match &problem {
                    TaskProblem::EmptyText => t!(i18n, ids::PANELS_TODO_REFUSED_EMPTY),
                    TaskProblem::TooLong => {
                        t!(i18n, ids::PANELS_TODO_REFUSED_TOO_LONG, "max" => MAX_TASK_CHARS)
                    }
                    TaskProblem::Unreadable => t!(i18n, ids::PANELS_TODO_UNREADABLE),
                    TaskProblem::UnknownTask(_) => t!(i18n, ids::PANELS_TODO_REFUSED_UNKNOWN),
                    TaskProblem::NotStored(why) => {
                        t!(i18n, ids::PANELS_TODO_REFUSED_NOT_STORED, "why" => why.as_str())
                    }
                    TaskProblem::Held(why) => {
                        t!(i18n, ids::PANELS_TODO_REFUSED, "why" => why.as_str())
                    }
                }
                .into_string();
                crate::diagnostics::log_warning(line);
                false
            }
        }
    }

    /// Apply one To-Do edit to the project's data as one step of its General
    /// history and mark the `.snxprj` dirty: the panel's one commit path.
    /// `Ok(false)` when nothing changed or the project is no longer loaded.
    /// A held project file (#3076) is a refusal.
    pub(crate) fn apply_project_task(
        &mut self,
        project_id: ProjectId,
        command: &ProjectTaskCommand,
    ) -> Result<bool, TaskProblem> {
        let edit = crate::extension::EditKind::Edit;
        if let Some(line) = self.refuse_if_project_leased(project_id, edit) {
            return Err(TaskProblem::Held(line));
        }
        if !self
            .document_state
            .apply_project_task(project_id, command)?
        {
            return Ok(false);
        }
        self.refresh_panel_ctx();
        Ok(true)
    }

    /// Keep the panel's view current; runs after every message. Cheap while
    /// the panel is closed or nothing it shows changed.
    pub(crate) fn sync_todo_panel(&mut self) {
        self.show_pending_todo_board();
        self.drop_orphan_todo_edit();
        if !self.is_panel_open(PanelKind::Todo) {
            self.ui_state.todo.built_from = None;
            return;
        }
        let key = self.todo_key();
        if self.ui_state.todo.built_from.as_ref() == Some(&key) {
            return;
        }
        let view = self.todo_view(&key);
        self.ui_state.todo.built_from = Some(key);
        self.document_view.panel_ctx.todo = Arc::new(view);
    }

    /// Drop an open edit once the panel or the edit's project is closed, or
    /// its task is gone (an undo of its add, #3575): no box shows it any
    /// more, so it would only take a later Esc (#3551), and a task added
    /// later under the same id would open with its text. A panel behind
    /// another dock tab keeps it, as another project in view does; Esc
    /// passes it by (`cancel_todo_edit`).
    fn drop_orphan_todo_edit(&mut self) {
        let Some(edit) = self.ui_state.todo.editing.as_ref() else {
            return;
        };
        let project = self.document_state.project_by_id(edit.project);
        // An unreadable list says nothing of the task, so it keeps the edit.
        let task_gone = project
            .and_then(|p| p.data.project_tasks().ok())
            .is_some_and(|tasks| tasks.iter().all(|task| task.id != edit.id));
        if project.is_none() || task_gone || !self.is_panel_open(PanelKind::Todo) {
            self.ui_state.todo.editing = None;
        }
    }
}

fn settle_todo_edit(app: &mut Signex) -> bool {
    // A box not shown in the main window's dock is not hidden by a surface.
    let shown =
        app.todo_edit_in_view().is_some() && app.document_view.dock.is_frontmost(PanelKind::Todo);
    if !shown {
        return true;
    }
    app.submit_todo_edit();
    app.ui_state.todo.editing.is_none()
}
