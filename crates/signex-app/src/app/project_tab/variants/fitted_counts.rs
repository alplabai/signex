//! The fitted counts shown outside the Variant Manager (the status bar's
//! variant list, #3152, mockup row 59 a): read from the Manager's parts
//! read with the project's variant settings laid over it, and only while
//! that read holds ([`parts_read_holds`]), so a count is never stale.

use signex_output::FittedCounts;

use super::parts_read_holds;
use crate::app::Signex;
use crate::app::state::ProjectId;

impl Signex {
    /// How many parts Base and each variant of `project_id` fit, in the
    /// Variant Manager's order, out of the parts read; `None` while no parts
    /// read holds.
    pub(crate) fn current_fitted_counts(&self, project_id: ProjectId) -> Option<FittedCounts> {
        let project = self.document_state.project_by_id(project_id)?;
        let tab = self.document_view.project_tabs.get(&project_id)?;
        if !parts_read_holds(tab, project, self.document_state.sheet_content_epoch) {
            return None;
        }
        let matrix = tab.variant_parts.as_deref()?.as_ref().ok()?;
        let data = &project.data;
        let shown = matrix.with_settings(&data.variant_settings);
        Some(shown.fitted_counts(&data.variant_definitions))
    }
}
