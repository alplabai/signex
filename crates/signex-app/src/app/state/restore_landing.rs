//! What a finished History restore does to its document (#859), as core
//! operations of [`DocumentState`]: the restored version replaces it, its
//! edits win, or it was not given the version and stays unsaved. The app
//! side, which runs the restore, installs what was read and tells the
//! person, is `handlers/document_files/history.rs`.

use std::path::Path;

use super::DocumentState;
use crate::app::document_read::Finished;
use crate::app::restore_job::{EditStamp, RestoreFailure};
use crate::persist::{ContentHash, DiskDrift};

/// A restore whose worker reported.
pub(crate) struct EndedRestore<T> {
    /// How the report relates to the claim it started under.
    pub(crate) finished: Finished,
    /// The stamp of the document when it started.
    pub(crate) started_from: EditStamp,
    /// The index of a tab that shows the document now.
    pub(crate) shown_at: Option<usize>,
    pub(crate) result: Result<T, RestoreFailure>,
}

/// What becomes of a finished restore of `T`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum RestoreEnd<T> {
    /// Nothing in memory takes it; `has_edits` when unsaved work stands
    /// beside the restored file.
    NotApplied {
        has_edits: bool,
        result: Result<T, RestoreFailure>,
    },
    /// Nothing was written: the file holds something else.
    DiskChanged(DiskDrift),
    /// Nothing was written: what the file `held` cannot be read.
    Unreadable { held: ContentHash, why: String },
    /// Nothing was written, for this reason.
    NotRestored(String),
    /// Whether the file was restored is not known; the document is unsaved.
    Unanswered(String),
    /// The document was edited meanwhile: its edits stay, unsaved.
    EditsWin,
    /// The file is restored: `read` replaces the document of the tab at
    /// `tab` as it is at `read_from`, or its failure drops that one. The
    /// document is unsaved until then.
    Lands {
        tab: usize,
        read_from: EditStamp,
        read: Result<T, RestoreFailure>,
    },
}

impl DocumentState {
    /// The restore of the document at `path` ended.
    pub(crate) fn restore_ended<T>(
        &mut self,
        path: &Path,
        ended: EndedRestore<T>,
    ) -> RestoreEnd<T> {
        let EndedRestore {
            finished,
            started_from,
            shown_at,
            result,
        } = ended;
        let wrote = (result.as_ref()).map_or_else(RestoreFailure::may_have_written, |_| true);
        // A cancelled restore may meet a tab reopened for the same file. If
        // it holds no edits, the restored file is what it should show. An
        // edited one keeps its edits.
        let is_reopened_clean =
            finished == Finished::Cancelled && wrote && !self.is_document_dirty(path);
        let takes_it = finished == Finished::Current || is_reopened_clean;
        let Some(tab) = shown_at.filter(|_| takes_it) else {
            // Edits survive a closed tab as a parked draft, so unsaved work
            // is judged by the dirty marker, not only by an open tab.
            let has_edits = wrote && (shown_at.is_some() || self.is_document_dirty(path));
            if wrote {
                self.keep_unsaved_beside_restore(path);
            }
            return RestoreEnd::NotApplied { has_edits, result };
        };
        match result {
            Err(RestoreFailure::DiskChanged(drift)) => return RestoreEnd::DiskChanged(drift),
            Err(RestoreFailure::Unreadable { held, why }) => {
                return RestoreEnd::Unreadable { held, why };
            }
            Err(RestoreFailure::NotRestored(why)) => return RestoreEnd::NotRestored(why),
            Err(RestoreFailure::Unanswered(why)) => {
                self.keep_unsaved_beside_restore(path);
                return RestoreEnd::Unanswered(why);
            }
            Ok(_) | Err(RestoreFailure::NotReloaded { .. }) => {}
        }
        // What a tab reopened clean shows now is what the file replaces.
        let read_from = self.edit_stamp(path);
        if finished == Finished::Current && read_from != started_from {
            self.forget_save_point_of(path);
            self.mark_document_dirty(path);
            return RestoreEnd::EditsWin;
        }
        // The file is back on disk: a reload that matches it clears this.
        self.mark_document_dirty(path);
        RestoreEnd::Lands {
            tab,
            read_from,
            read: result,
        }
    }

    /// The file at `path` holds, or may hold, a restored version that the
    /// sheet, board or block diagram that survives (open, or parked with its
    /// edits) was not given: undoing back to its save point must not read
    /// clean. Held or not, the rewritten file is a change (ADR-0008 D7).
    fn keep_unsaved_beside_restore(&mut self, path: &Path) {
        self.forget_save_point_of(path);
        if self.engines.contains_key(path) || self.holds_pcb(path) {
            self.mark_document_dirty(path);
        }
        self.note_document_changed(path);
    }

    /// The save point of the document at `path` names the file as it was
    /// before it was rewritten.
    fn forget_save_point_of(&mut self, path: &Path) {
        if let Some(engine) = self.engines.get_mut(path) {
            engine.forget_save_point();
        }
        self.forget_board_save_point(path);
        self.forget_block_diagram_save_point(path);
    }
}

#[cfg(test)]
#[path = "restore_landing_tests.rs"]
mod tests;
