//! The end of a save of a sheet, a board or another document saved the way a
//! sheet is (ADR-0006), as one core operation of [`DocumentState`]: in which
//! order its records, its dirty mark and the pictures it owes are settled.
//! The single steps are in `save_landing.rs`, the app side is
//! `handlers/document_files/save_async.rs`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use signex_types::image_asset::PendingImageCopy;

use super::step_lease::AskLease;
use super::{CommitBytes, DocumentState, SaveEnd};
use crate::persist::SaveOutcome;

/// A document as its save wrote it, or tried to.
pub(crate) struct WrittenDocument {
    pub(crate) path: PathBuf,
    /// The document's own path, under a Save As.
    pub(crate) save_as_from: Option<PathBuf>,
    pub(crate) revision: u64,
    pub(crate) saved: CommitBytes,
}

/// What a landing needs from outside the core.
pub(crate) struct LandingAnswers<'a> {
    pub(crate) now: SystemTime,
    pub(crate) lease: AskLease<'a>,
    /// The documents a window of their own holds open.
    pub(crate) undocked: &'a HashSet<PathBuf>,
}

/// What the end of a document's save left. `unwritten` are the spellings of
/// its file that lost the ordering race and stay unsaved.
pub(crate) enum DocumentLanding {
    /// Nothing of this save is on disk.
    NotWritten {
        end: SaveEnd,
        unwritten: Vec<PathBuf>,
    },
    /// `is_clean` when the document still is what was written.
    Saved {
        is_clean: bool,
        unwritten: Vec<PathBuf>,
    },
    /// A Save As wrote its copy, and its kind says what the open document
    /// does now; then [`DocumentState::settle_landed_save`] with the
    /// `picture_root`. `pictures` are the copies it landed.
    Copied {
        pictures: Vec<PendingImageCopy>,
        picture_root: PathBuf,
    },
}

impl DocumentState {
    /// The save of `written` ended with `result`. In this order: the pictures
    /// a Save As landed are released, written or not; the records take the
    /// end; later saves compare with the new file; the pictures' folder is
    /// taken, before a Save As moves its project's entry (#3275); the
    /// document is marked; what it still owes keeps it unsaved.
    pub(crate) fn land_document_save(
        &mut self,
        written: &WrittenDocument,
        result: Result<SaveOutcome, String>,
        answers: &LandingAnswers<'_>,
    ) -> DocumentLanding {
        let path = written.path.as_path();
        let from = written.save_as_from.as_deref();
        let pictures = from.map(|_| self.take_save_as_landed_copies(path));
        match self.document_save_ended(path, from, result) {
            SaveEnd::Written => {}
            SaveEnd::Superseded => {
                return DocumentLanding::NotWritten {
                    end: SaveEnd::Superseded,
                    unwritten: self.take_unwritten_spellings(path),
                };
            }
            end => {
                return DocumentLanding::NotWritten {
                    end,
                    unwritten: Vec::new(),
                };
            }
        }
        self.note_written_version(path, &written.saved, answers.now);
        let source = from.unwrap_or(path);
        let picture_root = self.picture_root_of_save(source, path, answers.lease);
        if let Some(pictures) = pictures {
            return DocumentLanding::Copied {
                pictures,
                picture_root,
            };
        }
        let is_clean = self.own_file_landed(path, written.revision, answers.undocked);
        DocumentLanding::Saved {
            is_clean,
            unwritten: self.settle_landed_save(path, &picture_root),
        }
    }

    /// The document at `path` landed in its own file as it was at `revision`.
    /// True, and the document clean unless a picture it shows still owes its
    /// copy, when it still is that.
    pub(crate) fn own_file_landed(
        &mut self,
        path: &Path,
        revision: u64,
        undocked: &HashSet<PathBuf>,
    ) -> bool {
        let is_unchanged = self.save_landed(path, revision);
        if is_unchanged {
            let owes_copy = self.owes_image_copy(path, &self.image_root(path));
            self.finish_clean_save(path, owes_copy, undocked);
        }
        is_unchanged
    }

    /// The last of every landed save, once the document is marked: a picture
    /// it shows whose copy into `picture_root` failed keeps it unsaved, a
    /// Save As included. The spellings of the file that were not written.
    pub(crate) fn settle_landed_save(&mut self, path: &Path, picture_root: &Path) -> Vec<PathBuf> {
        self.keep_unsaved_while_copy_owed(path, picture_root);
        self.take_unwritten_spellings(path)
    }
}

#[cfg(test)]
#[path = "document_landing_tests.rs"]
mod tests;
