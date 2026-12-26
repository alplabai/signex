//! The one list of unsaved documents the title count, Save All enablement
//! and `has_dirty_documents` read (#661).
//!
//! Files come from the dirty path set plus the dirty drafts and a board's
//! unapplied sketch (#2234). A member the
//! app has no document for (a library manifest, a draft save in flight whose
//! editor closed, a case-variant spelling) is listed like any other. Component
//! rows live outside the set and are listed apart: a row with unsaved work
//! (its dirty flag, or a half-typed value, #2132).

use std::path::PathBuf;

use crate::app::Signex;
use crate::app::state::DocumentState;
use crate::app::state::document_kinds::document_kinds;
use crate::library::state::EditorAddress;

/// Everything with unsaved edits: files, and rows with unsaved work.
#[derive(Debug, Default)]
pub(crate) struct UnsavedDocuments {
    pub files: Vec<PathBuf>,
    pub rows: Vec<EditorAddress>,
}

impl DocumentState {
    /// Every unsaved file's path, sorted, one entry per path.
    pub(crate) fn unsaved_files(&self) -> Vec<PathBuf> {
        let mut paths = self.unsaved_drafts();
        paths.extend(self.stored_dirty_paths().cloned());
        paths.sort();
        paths.dedup();
        paths
    }

    /// The unsaved files that are symbol or footprint drafts: what the Close
    /// Project and Close Library prompts place by their owning library.
    pub(crate) fn unsaved_drafts(&self) -> Vec<PathBuf> {
        let mut paths: Vec<PathBuf> = document_kinds()
            .into_iter()
            .flat_map(|kind| kind.unsaved_drafts(self))
            .collect();
        paths.sort();
        paths.dedup();
        paths
    }
}

impl Signex {
    /// The unsaved files and the dirty Component rows.
    pub(crate) fn unsaved_set(&self) -> UnsavedDocuments {
        unsaved_set(self)
    }

    /// Is anything unsaved? [`Self::unsaved_set`]'s `!is_empty()`, but it stops
    /// at the first unsaved document and sorts nothing.
    pub(crate) fn has_unsaved(&self) -> bool {
        has_unsaved(self)
    }

    /// How many files are unsaved: the title bar's "N unsaved".
    pub(crate) fn unsaved_file_count(&self) -> usize {
        unsaved_file_count(self)
    }
}

fn unsaved_set(app: &Signex) -> UnsavedDocuments {
    let mut files = app.document_state.unsaved_files();
    let mut rows = Vec::new();
    for kind in document_kinds() {
        let more = kind.unsaved_elsewhere(app);
        files.extend(more.files);
        rows.extend(more.rows);
    }
    files.sort();
    files.dedup();
    UnsavedDocuments { files, rows }
}

fn has_unsaved(app: &Signex) -> bool {
    let docs = &app.document_state;
    docs.stored_dirty_paths().next().is_some()
        || document_kinds().into_iter().any(|kind| {
            !kind.unsaved_drafts(docs).is_empty() || !kind.unsaved_elsewhere(app).is_empty()
        })
}

fn unsaved_file_count(app: &Signex) -> usize {
    app.unsaved_set().files.len()
}

impl UnsavedDocuments {
    /// The files' paths, sorted: the order the quit prompt lists them in.
    pub(crate) fn paths(&self) -> Vec<PathBuf> {
        self.files.clone()
    }

    /// Does Save All have anything to write?
    pub(crate) fn is_empty(&self) -> bool {
        self.files.is_empty() && self.rows.is_empty()
    }
}
