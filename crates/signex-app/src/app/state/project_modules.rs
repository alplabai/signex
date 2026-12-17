//! A modules edit on a project (#3666), as a core operation of
//! [`DocumentState`]: on the project's General history, with the `.snxprj`
//! dirty mark kept in step. The app side, which asks the lease hook and
//! refreshes the panel, is `crate::app::project_tab::layout`.

use signex_engine::ProjectModulesCommand;
use signex_types::project::LayoutProblem;

use super::{DocumentState, ProjectId};

impl DocumentState {
    /// Apply `command` to project `id` on its General history. `Ok(true)`
    /// when the modules changed (the dirty mark is synced and ERC's results
    /// go stale, its layout checks read the modules), `Ok(false)` when
    /// nothing changed or the project is not loaded.
    pub(crate) fn apply_project_modules(
        &mut self,
        id: ProjectId,
        command: &ProjectModulesCommand,
    ) -> Result<bool, LayoutProblem> {
        self.note_project_clean_state(id);
        let Some(project) = self.projects.iter_mut().find(|p| p.id == id) else {
            return Ok(false);
        };
        let history = self.general_history.entry(id).or_default();
        if !history.apply_modules(&mut project.data, command)? {
            return Ok(false);
        }
        self.sync_project_history_dirty(id, true);
        Ok(true)
    }
}
