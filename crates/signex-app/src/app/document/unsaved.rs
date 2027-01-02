//! The one list of unsaved documents the title count, Save All enablement
//! and `has_dirty_documents` read (#661).
//!
//! Files come from the dirty path set plus the dirty drafts and a board's
//! unapplied sketch (#2234). A member the
//! app has no document for (a library manifest, a draft save in flight whose
//! editor closed, a case-variant spelling) is listed like any other. Component
//! rows live outside the set and are listed apart: a row with unsaved work
//! (its dirty flag, or a half-typed value, #2132). What counts is decided in
//! `state/unsaved_work.rs`; here the kinds say what the interface holds.

use std::path::PathBuf;

use crate::app::Signex;
use crate::app::state::document_kinds::document_kinds;
use crate::app::state::{LibraryAnswers, UnsavedDocuments};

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

/// The unsaved work the kinds hold apart from the dirty marks and the drafts.
pub(crate) fn unsaved_elsewhere(app: &Signex) -> UnsavedDocuments {
    let mut held = UnsavedDocuments::default();
    for kind in document_kinds() {
        let more = kind.unsaved_elsewhere(app);
        held.files.extend(more.files);
        held.rows.extend(more.rows);
    }
    held
}

/// What a close is told of the open libraries.
pub(crate) fn library_answers(app: &Signex) -> LibraryAnswers {
    LibraryAnswers {
        rows: app.library.dirty_editors(&app.document_state.row_drafts),
        open: open_library_files(app),
    }
}

/// The `.snxlib` files that are open.
pub(crate) fn open_library_files(app: &Signex) -> Vec<PathBuf> {
    (app.library.open_libraries.iter())
        .map(|library| library.root.clone())
        .collect()
}

fn unsaved_set(app: &Signex) -> UnsavedDocuments {
    app.document_state.unsaved_work(unsaved_elsewhere(app))
}

fn has_unsaved(app: &Signex) -> bool {
    app.document_state.has_unsaved_work(|| {
        (document_kinds().into_iter()).any(|kind| !kind.unsaved_elsewhere(app).is_empty())
    })
}

fn unsaved_file_count(app: &Signex) -> usize {
    app.unsaved_set().files.len()
}
