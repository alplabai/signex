//! Storing an extension's value in a project (#3074), as a core operation of
//! [`DocumentState`]: on the project's General history, with the `.snxprj`
//! dirty mark kept in step. The app side, which asks the lease hook and says
//! what happened, is `crate::app::project_tab::extension_sections`.

use signex_engine::ProjectExtensionCommand;
use signex_types::project::ExtensionDataError;

use super::{DocumentState, ProjectId};

impl DocumentState {
    /// Apply `command` to project `id` on its General history. `Ok(true)`
    /// when the value changed (the project's dirty mark is synced),
    /// `Ok(false)` when it was the value already stored; `None` when the
    /// project is not loaded.
    pub(crate) fn apply_project_extension_data(
        &mut self,
        id: ProjectId,
        command: &ProjectExtensionCommand,
    ) -> Option<Result<bool, ExtensionDataError>> {
        self.note_project_clean_state(id);
        let project = self.projects.iter_mut().find(|p| p.id == id)?;
        let history = self.general_history.entry(id).or_default();
        let applied = history.apply_extension_data(&mut project.data, command);
        if matches!(applied, Ok(true)) {
            self.sync_project_history_dirty(id, false);
        }
        Some(applied)
    }
}
