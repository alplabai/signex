//! What the export part of a BOM Studio tab holds: whether the Export
//! popover is open, which way approved MPNs go into a CSV or XLSX, and, for
//! a tab opened from a `.snxbom`, the snapshot it shows.

use std::path::PathBuf;

use super::approved::ApprovedBook;

/// How the approved MPNs of a line go into a CSV or XLSX (mockup row 113,
/// "Approved MPNs in CSV / XLSX"; DECISIONS item 11 makes extra columns the
/// default).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Alternates {
    /// The line's preferred MPN only.
    PreferredOnly,
    /// MPN 2, Manufacturer 2, MPN 3, ... after the shown columns.
    #[default]
    ExtraColumns,
    /// One row per further MPN, under its line.
    ExtraRows,
}

/// The Export popover of one tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ExportState {
    pub is_open: bool,
    pub alternates: Alternates,
}

/// A tab that shows a `.snxbom` read from `file`: no project builds it and
/// nothing in it is edited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotMeta {
    /// The `.snxbom` the tab was read from.
    pub file: PathBuf,
    /// When the snapshot was taken, as the file says it.
    pub taken_at: String,
    /// The project it was taken from, as the file names it.
    pub project: String,
    /// The approved MPNs each line of the file lists, preferred first.
    pub approved: ApprovedBook,
}
