//! The rest of a sheet's project for a project-wide Update from library
//! (#2212, DECISIONS 2026-11-27): the worker reads the project's closed
//! sheets that place a library symbol being updated, so the completion can
//! change every placement as one undo group (`app/sheet_write.rs`).

use std::path::PathBuf;

use signex_types::schematic::SchematicSheet;

use crate::app::CaseFold;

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
    /// Sheets of the project that could not be read, and why.
    pub unreadable: Vec<(PathBuf, String)>,
}

/// Read the closed sheets `scope` reaches and keep those placing one of
/// `lib_ids`. Blocking; runs in the apply worker.
pub(super) fn read_closed(scope: &ProjectScope, lib_ids: &[&str]) -> ClosedRead {
    let set = crate::app::project_sheets::assemble_from_seeds(
        &|_| None,
        &scope.seeds,
        &scope.open,
        scope.fold,
    );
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
    let mut unreadable = set.unreadable;
    unreadable.sort();
    ClosedRead { sheets, unreadable }
}
