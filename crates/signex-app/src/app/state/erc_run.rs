//! The writes to the ERC run state and results, which live in the core
//! (`DocumentState::erc`, `app/core/checks/erc.rs`; ADR-0006 slice 4b,
//! #2448). Reads go through the field; a handler writes through these.

use std::path::PathBuf;

use super::DocumentState;
use crate::app::core::checks::erc::{ErcRunOutcome, PageFrames};

impl DocumentState {
    /// [`ErcRun::begin`](crate::app::core::checks::erc::ErcRun::begin) on
    /// the sheets as they are now.
    pub(crate) fn begin_erc_run(&mut self) -> u64 {
        self.erc.begin(self.sheet_edit_epoch)
    }

    /// [`ErcRun::end`](crate::app::core::checks::erc::ErcRun::end).
    pub(crate) fn end_erc_run(&mut self, generation: u64) -> bool {
        self.erc.end(generation)
    }

    /// [`ErcRun::keep`](crate::app::core::checks::erc::ErcRun::keep).
    pub(crate) fn keep_erc_outcome(&mut self, outcome: &ErcRunOutcome) {
        self.erc.keep(outcome);
    }

    /// [`ErcRun::clear`](crate::app::core::checks::erc::ErcRun::clear) at
    /// the sheets' current epoch.
    pub(crate) fn clear_erc_results(&mut self) {
        self.erc.clear(self.sheet_edit_epoch);
    }

    /// [`ErcRun::file_sheet`](crate::app::core::checks::erc::ErcRun::file_sheet).
    pub(crate) fn file_erc_sheet(&mut self, path: PathBuf, findings: Vec<signex_erc::Violation>) {
        self.erc.file_sheet(path, findings);
    }

    /// [`ErcRun::add_page_frames`](crate::app::core::checks::erc::ErcRun::add_page_frames).
    pub(crate) fn add_erc_page_frames(&mut self, frames: &PageFrames) {
        self.erc.add_page_frames(frames);
    }
}
