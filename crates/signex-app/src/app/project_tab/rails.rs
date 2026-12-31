//! The commit of a power rail edit (#2943; a net's nominal voltage and
//! tolerance): one step of the project's General history that marks the
//! `.snxprj` dirty and writes nothing until Save. `project_set_rail` is
//! planned by the core (`state/commands/project_data.rs`).

use signex_engine::ProjectRailCommand;
use signex_types::project::RailProblem;

use crate::app::Signex;
use crate::app::state::ProjectId;

impl Signex {
    /// Apply one rails edit to the project's data as one step of its General
    /// history and mark the `.snxprj` dirty. `Ok(false)` when nothing
    /// changed or the project is no longer loaded; `Held` with the reason
    /// when the project file may not change now.
    pub(crate) fn apply_project_rail(
        &mut self,
        project_id: ProjectId,
        command: &ProjectRailCommand,
    ) -> Result<bool, RailProblem> {
        let edit = crate::extension::EditKind::Edit;
        if let Some(held) = self.refuse_if_project_leased(project_id, edit) {
            return Err(RailProblem::Held(held));
        }
        let document = &mut self.document_state;
        document.note_project_clean_state(project_id);
        let Some(project) = document.projects.iter_mut().find(|p| p.id == project_id) else {
            crate::diagnostics::log_warning(
                "Project tab: the project was closed; the edit was dropped",
            );
            return Ok(false);
        };
        let history = document.general_history.entry(project_id).or_default();
        if !history.apply_rail(&mut project.data, command)? {
            return Ok(false);
        }
        // Rails are not read by ERC: no ERC result goes stale.
        document.sync_project_history_dirty(project_id, false);
        self.after_project_general_change(false);
        Ok(true)
    }
}
