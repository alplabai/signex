//! An edit of a project's design checklist (#1291), as a core operation of
//! [`DocumentState`]: on the project's General history, with the `.snxprj`
//! dirty mark kept in step. The app side, which asks the lease hook and
//! refreshes the panel, is `crate::app::project_tab::checklist`.

use signex_engine::ProjectChecklistCommand;
use signex_types::project::ChecklistProblem;

use super::{DocumentState, ProjectId};

impl DocumentState {
    /// Apply `command` to project `id` on its General history. `Ok(true)`
    /// when the checklist changed (the dirty mark is synced), `Ok(false)`
    /// when nothing changed or the project is not loaded.
    pub(crate) fn apply_project_checklist(
        &mut self,
        id: ProjectId,
        command: &ProjectChecklistCommand,
    ) -> Result<bool, ChecklistProblem> {
        self.note_project_clean_state(id);
        let Some(project) = self.projects.iter_mut().find(|p| p.id == id) else {
            return Ok(false);
        };
        let history = self.general_history.entry(id).or_default();
        if !history.apply_checklist(&mut project.data, command)? {
            return Ok(false);
        }
        self.sync_project_history_dirty(id, false);
        Ok(true)
    }
}
