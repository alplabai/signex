//! The Variant Manager's parts read as readers outside the Manager see it
//! (the Variants panel, #3153; the status bar's variant list, #3152,
//! mockup row 59 a): only while that read holds ([`parts_read_holds`]), so
//! a count, cost or change is never shown from a stale read.

use signex_output::{FittedCounts, VariantMatrix};

use super::{PartsReadError, PartsReadInputs, parts_read_holds};
use crate::app::Signex;
use crate::app::state::ProjectId;

impl Signex {
    /// The parts read of `project_id` (a failed one too) while it holds
    /// now; `None` before one lands or once it no longer holds.
    pub(crate) fn current_variant_parts(
        &self,
        project_id: ProjectId,
    ) -> Option<&Result<VariantMatrix, PartsReadError>> {
        current_variant_parts(self, project_id)
    }

    /// How many parts Base and each variant of `project_id` fit, in the
    /// Variant Manager's order, out of the parts read, counted as the
    /// Variants panel counts; `None` while no parts read holds.
    pub(crate) fn current_fitted_counts(&self, project_id: ProjectId) -> Option<FittedCounts> {
        current_fitted_counts(self, project_id)
    }

    /// The parts read of `project_id` the board decides a part on a closed
    /// sheet from (#3377): one read for the variant names and project inputs
    /// the project has now. A sheet edit since does not drop it, as the
    /// board decides a part on an open sheet from that sheet. `None` before a
    /// read lands, for a failed one, or once the project's inputs moved or a
    /// branch switch changed files. An output reads the closed sheets itself
    /// (`board_output::marks`). With it, what changes when a read starts or
    /// lands: the generation and whether one is under way.
    pub(crate) fn closed_sheet_parts(
        &self,
        project_id: ProjectId,
    ) -> Option<((u64, bool), &VariantMatrix)> {
        closed_sheet_parts(self, project_id)
    }
}

fn current_variant_parts(
    app: &Signex,
    project_id: ProjectId,
) -> Option<&Result<VariantMatrix, PartsReadError>> {
    let project = app.document_state.project_by_id(project_id)?;
    let tab = app.document_view.project_tabs.get(&project_id)?;
    let epoch = app.document_state.sheet_content_epoch;
    if !parts_read_holds(tab, project, epoch) {
        return None;
    }
    tab.variant_parts.as_deref()
}

fn current_fitted_counts(app: &Signex, project_id: ProjectId) -> Option<FittedCounts> {
    let matrix = app.current_variant_parts(project_id)?.as_ref().ok()?;
    let data = &app.document_state.project_by_id(project_id)?.data;
    let shown = matrix.with_settings(&data.variant_settings);
    Some(shown.fitted_counts(&data.variant_definitions))
}

fn closed_sheet_parts(
    app: &Signex,
    project_id: ProjectId,
) -> Option<((u64, bool), &VariantMatrix)> {
    let project = app.document_state.project_by_id(project_id)?;
    let tab = app.document_view.project_tabs.get(&project_id)?;
    let Some(Ok(matrix)) = tab.variant_parts.as_deref() else {
        return None;
    };
    let holds = app
        .document_state
        .has_sheet_files_of(tab.variant_parts_epoch)
        && super::read_for(matrix, &project.data.variant_definitions)
        && tab.variant_parts_inputs.as_ref() == Some(&PartsReadInputs::of(project));
    let read = (tab.variant_parts_generation, tab.variant_parts_reading);
    holds.then_some((read, matrix))
}
