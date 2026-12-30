//! The window's way to a board's last DRC run, which the core reads
//! (`state/queries/drc_run.rs`).

use std::path::Path;

use crate::app::Signex;
use crate::app::state::queries::DrcRun;

impl Signex {
    /// [`DocumentState::drc_run_for`](crate::app::state::DocumentState::drc_run_for).
    pub(crate) fn drc_run_for(&self, path: &Path) -> Option<DrcRun<'_>> {
        self.document_state.drc_run_for(path)
    }
}
