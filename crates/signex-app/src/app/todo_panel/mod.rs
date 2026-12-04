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

/// The panel's state in the Model.
#[derive(Debug, Clone, Default)]
pub struct TodoPanelState {
    /// The new task's text.
    pub draft: String,
    /// The task being edited and its text as typed.
    pub editing: Option<(u64, String)>,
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
        self.document_state.active_document_project().map(|p| p.id)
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
                if let Some((_, draft)) = state.editing.as_mut() {
                    *draft = text;
                }
            }
            TodoMsg::EditSubmitted => self.submit_todo_edit(),
            TodoMsg::Deleted(id) => {
                if self.edit_todo(&ProjectTaskCommand::Remove { id }) {
                    let state = &mut self.ui_state.todo;
                    if state
                        .editing
                        .as_ref()
                        .is_some_and(|(editing, _)| *editing == id)
                    {
                        state.editing = None;
                    }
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

    /// Open task `id` for editing with its stored text.
    fn start_todo_edit(&mut self, id: u64) -> Task<Message> {
        let text = self.todo_project().and_then(|project| {
            let data = &self.document_state.project_by_id(project)?.data;
            let tasks = data.project_tasks().ok()?;
            tasks.into_iter().find(|task| task.id == id).map(|t| t.text)
        });
        let Some(text) = text else {
            return Task::none();
        };
        self.ui_state.todo.editing = Some((id, text));
        iced::widget::operation::focus(TODO_EDIT_INPUT_ID.clone())
    }

    /// Store the edited text; a refused text keeps the box open.
    fn submit_todo_edit(&mut self) {
        let Some((id, text)) = self.ui_state.todo.editing.clone() else {
            return;
        };
        if self.edit_todo(&ProjectTaskCommand::SetText { id, text }) {
            self.ui_state.todo.editing = None;
        }
    }

    /// Esc in an edited task puts its text back. Whether a box was open.
    pub(crate) fn cancel_todo_edit(&mut self) -> bool {
        self.ui_state.todo.editing.take().is_some()
    }

    /// Apply `command` to the project in view and say a refusal in the
    /// Messages panel. Whether the edit went through (changed or not).
    fn edit_todo(&mut self, command: &ProjectTaskCommand) -> bool {
        let Some(project) = self.todo_project() else {
            return false;
        };
        match self.apply_project_task(project, command) {
            Ok(_) => true,
            Err(problem) => {
                let i18n = Arc::clone(&self.ui_state.i18n);
                let why = problem.to_string();
                let line = match &problem {
                    TaskProblem::EmptyText => t!(i18n, ids::PANELS_TODO_REFUSED_EMPTY),
                    TaskProblem::TooLong => {
                        t!(i18n, ids::PANELS_TODO_REFUSED_TOO_LONG, "max" => MAX_TASK_CHARS)
                    }
                    TaskProblem::Unreadable => t!(i18n, ids::PANELS_TODO_UNREADABLE),
                    _ => t!(i18n, ids::PANELS_TODO_REFUSED, "why" => why.as_str()),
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
}
