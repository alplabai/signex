//! What the document state lets go of when a tab closes, as core operations
//! of [`DocumentState`]. Unsaved work is parked, never dropped: only what is
//! clean goes. The app side, which settles the document first and closes its
//! windows, is `handlers/document_tabs.rs`.

use std::path::Path;

use super::DocumentState;

/// What is left of a document once its tab went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AfterTabClose {
    /// No other tab shows its path.
    pub(crate) is_last_tab: bool,
    /// Its edits outlive the tab.
    pub(crate) is_unsaved: bool,
}

impl DocumentState {
    /// The tab at `path` is closing: park its sheet's engine when unsaved,
    /// drop it when clean.
    pub(crate) fn release_closing_document(&mut self, path: &Path) {
        // A History restore still running for this document must not land in
        // a tab reopened later, but its worker may still write the file, so
        // the claim stays (and saves stay refused) until it reports (#859).
        self.pending_restores.cancel_retaining(path);
        self.note_documents_changed();
        if self.is_document_dirty(path) {
            self.mark_closed_sheet_parked(path);
        } else {
            self.remove_engine(path);
        }
        if self.active_path.as_deref() == Some(path) {
            self.active_path = None;
        }
        // A loose sheet's designator note is keyed by its own path; forget it
        // so reopening the sheet says it again (a project's is forgotten on
        // project close).
        if self.document_project(path).is_none() {
            self.instance_note_scopes.remove(path);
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
        if !self.engines.contains_key(path) && !self.holds_pcb(path) {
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
