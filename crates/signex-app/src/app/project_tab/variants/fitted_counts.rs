//! The Variant Manager's parts read as readers outside the Manager see it
//! (the Variants panel, #3153; the status bar's variant list, #3152,
//! mockup row 59 a): only while that read holds ([`parts_read_holds`]), so
//! a count, cost or change is never shown from a stale read.

use signex_output::{FittedCounts, VariantMatrix};

use super::{PartsReadError, parts_read_holds};
use crate::app::Signex;
use crate::app::state::ProjectId;

impl Signex {
    /// The parts read of `project_id` (a failed one too) while it holds
    /// now; `None` before one lands or once it no longer holds.
    pub(crate) fn current_variant_parts(
        &self,
        project_id: ProjectId,
    ) -> Option<&Result<VariantMatrix, PartsReadError>> {
        let project = self.document_state.project_by_id(project_id)?;
        let tab = self.document_view.project_tabs.get(&project_id)?;
        let epoch = self.document_state.sheet_content_epoch;
        if !parts_read_holds(tab, project, epoch) {
            return None;
        }
        tab.variant_parts.as_deref()
    }

    /// How many parts Base and each variant of `project_id` fit, in the
    /// Variant Manager's order, out of the parts read, counted as the
    /// Variants panel counts; `None` while no parts read holds.
    pub(crate) fn current_fitted_counts(&self, project_id: ProjectId) -> Option<FittedCounts> {
        let matrix = self.current_variant_parts(project_id)?.as_ref().ok()?;
        let data = &self.document_state.project_by_id(project_id)?.data;
        let shown = matrix.with_settings(&data.variant_settings);
        Some(shown.fitted_counts(&data.variant_definitions))
    }
}
