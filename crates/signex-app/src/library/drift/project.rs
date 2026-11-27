//! The rest of a sheet's project for a project-wide Update from library
//! (#2212, DECISIONS 2026-11-27): the worker reads the project's closed
//! sheets that place a library symbol being updated, so the completion can
//! change every placement as one undo group (`app/sheet_write.rs`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;

use signex_types::schematic::SchematicSheet;

use crate::app::CaseFold;
use crate::library::closed_sheets::FileStamp;

/// Where the worker looks for the project's closed sheets, gathered in
/// `update` from memory.
#[derive(Debug, Clone)]
pub struct ProjectScope {
    /// The project's pages and root, and the children of its open sheets;
    /// no open sheet. The walk follows `child_sheets` down from them.
    pub seeds: Vec<PathBuf>,
    /// Every open sheet: never read, its engine is updated instead.
    pub open: Vec<PathBuf>,
    /// The project's key rules: a file reached twice is read once.
    pub fold: CaseFold,
}

/// What the worker read of the project's closed sheets.
#[derive(Debug, Clone, Default)]
pub struct ClosedRead {
    /// The closed sheets placing a wanted library symbol, by path, as read
    /// (with their bodies and their file's fingerprint).
    pub sheets: Vec<(PathBuf, SchematicSheet)>,
    /// The stamp of each of `sheets`' files, taken just before it was read:
    /// the completion states them again before it loads any copy
    /// (`app/sheet_write.rs`, `disk_changed`).
    pub stamps: Vec<(PathBuf, Option<FileStamp>)>,
    /// Sheets of the project that could not be read, and why.
    pub unreadable: Vec<(PathBuf, String)>,
}

/// The update read and the closed sheets of its project stated again before
/// it is applied: which of them changed since the read.
#[derive(Debug, Clone)]
pub struct ClosedSheetsChecked {
    /// The worker's read, applied once nothing changed.
    pub read: super::SymbolsRead,
    /// The changed files, or why they could not be stated.
    pub changed: Result<Vec<PathBuf>, String>,
}

/// Read the closed sheets `scope` reaches and keep those placing one of
/// `lib_ids`. Blocking; runs in the apply worker.
pub(super) fn read_closed(scope: &ProjectScope, lib_ids: &[&str]) -> ClosedRead {
    let stamped: RefCell<HashMap<PathBuf, Option<FileStamp>>> = RefCell::default();
    let set = crate::app::project_sheets::assemble_from_seeds(
        &|path| {
            // Asked just before the disk read: the stamp is of what is read.
            stamped
                .borrow_mut()
                .insert(path.to_path_buf(), FileStamp::of(path));
            None
        },
        &scope.seeds,
        &scope.open,
        scope.fold,
    );
    let mut stamped = stamped.into_inner();
    let mut sheets: Vec<(PathBuf, SchematicSheet)> = set
        .sheets
        .into_iter()
        .filter(|(_, sheet)| {
            sheet
                .symbols
                .iter()
                .any(|s| lib_ids.contains(&s.lib_id.as_str()))
        })
        .collect();
    sheets.sort_by(|a, b| a.0.cmp(&b.0));
    // A sheet read without a stamp counts as changed (`disk_changed`).
    let stamps = sheets
        .iter()
        .map(|(path, _)| (path.clone(), stamped.remove(path).flatten()))
        .collect();
    let mut unreadable = set.unreadable;
    unreadable.sort();
    ClosedRead {
        sheets,
        stamps,
        unreadable,
    }
}
