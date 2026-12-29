//! The writes to the ERC run state and results, which live in the core
//! (`DocumentState::erc`, `app/core/checks/erc.rs`; ADR-0006 slice 4b,
//! #2448). Reads go through the field; a handler writes through these.

use std::path::{Path, PathBuf};

use super::{DocumentState, LoadedProject};
use crate::app::TabKind;
use crate::app::core::checks::erc::{ErcRunOutcome, PageFrames};
use crate::app::core::project_id::ProjectId;

impl DocumentState {
    /// [`ErcRun::begin`](crate::app::core::checks::erc::ErcRun::begin) on
    /// the sheets as they are now, for the active document's project, with
    /// `main_view` the project the main window shows.
    pub(crate) fn begin_erc_run(&mut self, main_view: Option<ProjectId>) -> u64 {
        let project = self.active_document_project().map(|p| p.id);
        self.erc.begin(self.sheet_edit_epoch, project, main_view)
    }

    /// [`ErcRun::end`](crate::app::core::checks::erc::ErcRun::end).
    pub(crate) fn end_erc_run(&mut self, generation: u64) -> bool {
        self.erc.end(generation)
    }

    /// [`ErcRun::lands_in`](crate::app::core::checks::erc::ErcRun::lands_in)
    /// the open projects, with the active document's project in view (the
    /// main window's: a run's result lands on the main window).
    pub(crate) fn erc_run_lands_here(&self) -> bool {
        let in_view = self.active_document_project().map(|p| p.id);
        self.erc
            .lands_in(|id| self.project_by_id(id).is_some(), in_view)
    }

    /// [`ErcRun::was_run_for`](crate::app::core::checks::erc::ErcRun::was_run_for)
    /// the document in view: the one answer every front end reads (#4387).
    pub(crate) fn erc_was_run_here(&self) -> bool {
        let project = self.erc_project_in_view().map(|p| p.id);
        let owner = |sheet: &Path| self.document_project(sheet).map(|p| p.id);
        self.erc
            .was_run_for(project, self.active_path.as_deref(), owner)
    }

    /// The project an ERC result must be of to count for the document in
    /// view. A sheet answers with its owner, or none; a board or editor tab
    /// with its own project, or the one last active when it has none.
    pub(crate) fn erc_project_in_view(&self) -> Option<&LoadedProject> {
        let tab = match self.active_path.as_deref() {
            Some(path) => self.tabs.iter().find(|tab| tab.path == path),
            None => self.tabs.get(self.active_tab),
        };
        match tab {
            Some(tab) if !matches!(tab.kind, TabKind::Schematic) => self
                .project_of_tab(tab)
                .or_else(|| self.active_loaded_project()),
            _ => self.active_document_project(),
        }
    }

    /// [`ErcRun::forget_sheets`](crate::app::core::checks::erc::ErcRun::forget_sheets).
    pub(crate) fn forget_erc_sheets(&mut self, gone: &[PathBuf]) -> bool {
        self.erc.forget_sheets(gone)
    }

    /// [`ErcRun::forget_kept_run`](crate::app::core::checks::erc::ErcRun::forget_kept_run)
    /// when the kept results are of `project`, which is closing; a newer run
    /// that was dropped or failed does not count. Whether they went.
    pub(crate) fn forget_kept_erc_run_of(&mut self, project: ProjectId) -> bool {
        if self.erc.kept_project != Some(project) {
            return false;
        }
        self.erc.forget_kept_run();
        true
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
