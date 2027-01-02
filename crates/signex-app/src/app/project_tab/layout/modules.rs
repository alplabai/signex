//! The run of a module edit the core planned (#3666): one step of the
//! project's General history, for the commands and the GUI surfaces.

use signex_engine::ProjectModulesCommand;

use crate::app::Signex;
use crate::app::state::ProjectId;

impl Signex {
    /// Store `command`'s modules as one step of the project's General
    /// history and mark the `.snxprj` dirty. `Ok(false)` when nothing
    /// changed; `Err` is why it was refused (a held project file).
    pub(crate) fn apply_project_modules(
        &mut self,
        project_id: ProjectId,
        command: &ProjectModulesCommand,
    ) -> Result<bool, String> {
        let edit = crate::extension::EditKind::Edit;
        if let Some(line) = self.refuse_if_project_leased(project_id, edit) {
            return Err(line);
        }
        if self.document_state.project_by_id(project_id).is_none() {
            return Err("the project is no longer open".to_string());
        }
        let changed = self
            .document_state
            .apply_project_modules(project_id, command)
            .map_err(|why| why.to_string())?;
        if changed {
            self.after_project_general_change(false);
        }
        Ok(changed)
    }
}
