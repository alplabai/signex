//! What the document state lets go of when a tab closes or its document is
//! discarded, as core operations of [`DocumentState`]. Unsaved work is parked, never dropped: only what is
//! clean goes. The app side, which settles the document first and closes its
//! windows, is `handlers/document_tabs.rs`.

use std::path::Path;

use super::document_kinds::{PathTest, document_kinds};
use super::{DocumentState, ProjectId, TabInfo};

/// What is left of a document once its tab went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AfterTabClose {
    /// No other tab shows its path.
    pub(crate) is_last_tab: bool,
    /// Its edits outlive the tab.
    pub(crate) is_unsaved: bool,
}

impl DocumentState {
    /// The tab at `path` is closing: each kind releases what it holds there
    /// by path.
    pub(crate) fn release_closing_document(&mut self, path: &Path) {
        // A History restore still running for this document must not land in
        // a tab reopened later, but its worker may still write the file, so
        // the claim stays (and saves stay refused) until it reports (#859).
        self.pending_restores.cancel_retaining(path);
        self.note_documents_changed();
        for kind in document_kinds() {
            kind.release_closed(self, path);
        }
        if self.active_path.as_deref() == Some(path) {
            self.active_path = None;
        }
    }

    /// Park the engine of the sheet at `path` when unsaved, drop it when
    /// clean.
    pub(super) fn release_closed_sheet(&mut self, path: &Path) {
        if self.is_document_dirty(path) {
            self.mark_closed_sheet_parked(path);
        } else {
            self.remove_engine(path);
        }
        // A loose sheet's designator note is keyed by its own path; forget it
        // so reopening the sheet says it again (a project's is forgotten on
        // project close).
        if self.document_project(path).is_none() {
            self.instance_note_scopes.remove(path);
        }
    }

    /// Does the document at `path` outlive its tab? An unsaved one does in a
    /// close that parks (`park_dirty`), so quit, Close Project and Save All
    /// still see it; a discard keeps nothing.
    pub(crate) fn outlives_its_tab(&self, path: &Path, park_dirty: bool) -> bool {
        park_dirty && self.is_document_dirty(path)
    }

    /// The PCB tab at `idx` is closing: its board is parked, or goes with its
    /// mark. A board a failed History restore dropped leaves only the mark.
    pub(crate) fn release_closing_board(&mut self, idx: usize, park_dirty: bool) {
        let Some(path) = self.pcb_tab_path(idx).map(Path::to_path_buf) else {
            return;
        };
        let stays = self.outlives_its_tab(&path, park_dirty);
        match self.take_tab_board_engine(idx) {
            Some(engine) if stays => self.park_pcb_board(path, engine),
            _ => self.mark_document_clean(&path),
        }
    }

    /// The tab of the diagram at `path` closed. However it was closed, one
    /// with unsaved edits, or being written, stays held; any other goes, and
    /// a later open starts its own disk baseline. `true` when it went.
    pub(crate) fn release_closed_diagram(&mut self, path: &Path) -> bool {
        let diagrams = &mut self.block_diagrams;
        let stays = diagrams.saving.contains(path)
            || (diagrams.editors.get(path)).is_some_and(|editor| editor.is_dirty());
        if !stays {
            diagrams.editors.remove(path);
            self.document_saves.forget_disk_records(path);
        }
        !stays
    }

    /// The tab of the Export Job at `path` closed: its draft outlives it, or
    /// goes. The mark stays either way; a discard clears it.
    pub(crate) fn release_closed_output_job(&mut self, path: &Path, park_dirty: bool) {
        if !self.outlives_its_tab(path, park_dirty) {
            self.output_jobs.remove(path);
        }
    }

    /// A discard of the Export Job at `job`: a draft parked with no tab goes,
    /// so the next open reads the file.
    pub(crate) fn discard_parked_output_job(&mut self, job: &Path) {
        if !self.has_output_job_tab(job) {
            self.output_jobs.remove(job);
        }
    }

    /// Whether an Export Job tab shows `job`.
    pub(crate) fn has_output_job_tab(&self, job: &Path) -> bool {
        (self.tabs.iter()).any(|tab| tab.kind.is_output_job() && tab.path == job)
    }

    /// A discard of the notebook at `path`: its text goes, and its mark.
    /// Whose notebook it was.
    pub(crate) fn discard_notebook(&mut self, path: &Path) -> Option<ProjectId> {
        let id = self.notebook_at_path(path)?;
        self.notebooks.remove(&id);
        self.clear_document_dirty(path);
        Some(id)
    }

    /// A discard of the report held at `path`: it goes, and its mark.
    pub(crate) fn discard_generated_report(&mut self, path: &Path) {
        if let Some(id) = self.generated_report_at(path) {
            self.generated_reports.remove(&id);
            self.clear_document_dirty(path);
        }
    }

    /// Project `id` closed: its notebook and its report go with it.
    pub(crate) fn forget_project_pages(&mut self, id: ProjectId) {
        self.notebooks.remove(&id);
        self.generated_reports.remove(&id);
    }

    /// Take the tab at `idx` off the strip. The tab in view stays in view;
    /// when it is the last one and goes, the one before it is next.
    pub(crate) fn take_tab(&mut self, idx: usize) -> Option<TabInfo> {
        if idx >= self.tabs.len() {
            return None;
        }
        let tab = self.tabs.remove(idx);
        let active = self.active_tab;
        if active > 0 && (idx < active || active >= self.tabs.len()) {
            self.active_tab = active - 1;
        }
        Some(tab)
    }

    /// A project closes: each kind drops what it holds with no tab for the
    /// files `closes` names.
    pub(crate) fn sweep_with_project(&mut self, closes: PathTest<'_>) {
        for kind in document_kinds() {
            kind.sweep_with_project(self, closes);
        }
    }

    /// The tab at `path` is gone: forget the save records and check results
    /// nothing open or parked needs any more.
    pub(crate) fn forget_closed_document(&mut self, path: &Path) -> AfterTabClose {
        let after = AfterTabClose {
            is_last_tab: !self.tabs.iter().any(|tab| tab.path == path),
            is_unsaved: self.is_document_dirty(path),
        };
        if !after.is_last_tab {
            return after;
        }
        // A parked draft keeps its baseline; nothing left means a later engine
        // for the file must start without one (#1865).
        if !(document_kinds().into_iter()).any(|kind| kind.keeps_disk_records(self, path)) {
            self.document_saves.forget_disk_records(path);
        }
        // Nothing of the document is left: its save failure or queued save
        // must not name a later document at the same path.
        if !after.is_unsaved {
            self.document_saves.forget_where(|p| p == path);
        }
        self.forget_edit_checks(path);
        after
    }
}
