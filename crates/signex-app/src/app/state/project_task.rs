//! A To-Do edit on a project (#3505), as a core operation of
//! [`DocumentState`]: on the project's General history, with the `.snxprj`
//! dirty mark kept in step. The app side, which asks the lease hook and
//! refreshes the panel, is `crate::app::todo_panel`.

use signex_engine::ProjectTaskCommand;
use signex_types::project::TaskProblem;

use super::{DocumentState, ProjectId};

impl DocumentState {
    /// Apply `command` to project `id` on its General history. `Ok(true)`
    /// when the project's tasks changed (the dirty mark is synced),
    /// `Ok(false)` when nothing changed or the project is not loaded.
    pub(crate) fn apply_project_task(
        &mut self,
        id: ProjectId,
        command: &ProjectTaskCommand,
    ) -> Result<bool, TaskProblem> {
        self.note_project_clean_state(id);
        let Some(project) = self.projects.iter_mut().find(|p| p.id == id) else {
            return Ok(false);
        };
        let history = self.general_history.entry(id).or_default();
        if !history.apply_task(&mut project.data, command)? {
            return Ok(false);
        }
        self.sync_project_history_dirty(id, false);
        Ok(true)
    }
}
