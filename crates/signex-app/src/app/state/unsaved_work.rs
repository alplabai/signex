//! Which unsaved work counts, as core operations of [`DocumentState`]
//! (ADR-0006). The callers count different work, and each has an operation of
//! its own here:
//!
//! - the title count, Save All's enablement and Exit: every unsaved file, a
//!   board's unapplied sketch and the Component rows;
//! - Save All: every unsaved file and the rows, once the sketch went into
//!   its board;
//! - Exclude: the unsaved files under a path and the sheets with typed
//!   values that a save would keep, without the sketch and the rows;
//! - a branch switch (`switch_unsaved.rs`), Close Project and Close Library
//!   (`close_unsaved.rs`) each keep theirs there; what Exit does with its
//!   set is in `quit_unsaved.rs`.
//!
//! What only the interface holds comes in as an argument, never as a default:
//! work it was not told of would read as saved.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::DocumentState;
use super::scope::{CaseFold, path_is_under, path_key_with};
use crate::library::state::EditorAddress;

/// Everything with unsaved edits: files, and rows with unsaved work.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct UnsavedDocuments {
    pub files: Vec<PathBuf>,
    pub rows: Vec<EditorAddress>,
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

    /// Whether a file or a row here is not among those a prompt showed. One
    /// shown and gone since is none.
    pub(crate) fn has_unseen(&self, files: &[PathBuf], rows: &[EditorAddress]) -> bool {
        (self.files.iter()).any(|file| !files.contains(file))
            || (self.rows.iter()).any(|row| !rows.contains(row))
    }
}

/// The sheets with a value typed and not entered yet, of each kind an
/// Exclude counts. A typed timing source and a drawing value are not among
/// them.
pub(crate) struct TypedSheets {
    pub(crate) title_blocks: Vec<PathBuf>,
    pub(crate) variables: Vec<PathBuf>,
    /// Text typed into a note or a port's name.
    pub(crate) notes: Vec<PathBuf>,
    /// The zones a save would keep.
    pub(crate) zones: Vec<PathBuf>,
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
        let mut paths: Vec<PathBuf> = self.dirty_primitive_paths().collect();
        paths.sort();
        paths.dedup();
        paths
    }

    /// Everything unsaved: the files, with the work `elsewhere` the interface
    /// holds apart from them (a board's unapplied sketch, the rows).
    pub(crate) fn unsaved_work(&self, elsewhere: UnsavedDocuments) -> UnsavedDocuments {
        let mut files = self.unsaved_files();
        files.extend(elsewhere.files);
        files.sort();
        files.dedup();
        UnsavedDocuments {
            files,
            rows: elsewhere.rows,
        }
    }

    /// Is anything unsaved? [`Self::unsaved_work`]'s `!is_empty()`, but it
    /// stops at the first unsaved document and sorts nothing. The interface
    /// is asked whether it holds `any_elsewhere` only when no file is.
    pub(crate) fn has_unsaved_work(&self, any_elsewhere: impl FnOnce() -> bool) -> bool {
        self.stored_dirty_paths().next().is_some()
            || self.dirty_primitive_paths().next().is_some()
            || any_elsewhere()
    }

    /// What File ▸ Save All writes: every unsaved file and the unsaved
    /// `rows`. `None` writes nothing: all is saved, or the open documents did
    /// not settle (`is_settled`), because a board refused its sketch, and
    /// that holds the whole pass.
    pub(crate) fn save_all_work(
        &self,
        is_settled: bool,
        rows: Vec<EditorAddress>,
    ) -> Option<UnsavedDocuments> {
        let files = self.unsaved_files();
        let work = UnsavedDocuments { files, rows };
        (is_settled && !work.is_empty()).then_some(work)
    }

    /// The unsaved documents at or under `target`, sorted: what an Exclude
    /// asks about and a Delete loses. A sheet in `typed` is unsaved too: the
    /// typed value is what Save would write (#2027).
    pub(crate) fn unsaved_under(
        &self,
        typed: TypedSheets,
        target: &Path,
        fold: CaseFold,
    ) -> Vec<PathBuf> {
        // A project file's own dirty marker is metadata, not a document the
        // user can lose by excluding a row.
        let is_project_file = |path: &Path| {
            let key = path_key_with(path, fold);
            (self.projects.iter()).any(|project| path_key_with(&project.path, fold) == key)
        };
        let mut found: Vec<PathBuf> = (self.unsaved_files().into_iter())
            .chain(typed.title_blocks)
            .chain(typed.variables)
            .chain(typed.notes)
            .chain(typed.zones)
            .filter(|path| path_is_under(path, target, fold) && !is_project_file(path))
            .collect();
        found.sort();
        // One entry per file: the project's key rule decides what is the same
        // sheet (case, separators), not the spelling a draft was typed under.
        let mut seen = HashSet::new();
        found.retain(|path| seen.insert(path_key_with(path, fold)));
        found
    }
}

#[cfg(test)]
#[path = "unsaved_work_tests.rs"]
pub(super) mod tests;
