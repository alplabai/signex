//! Why the Project tab's Variants parts read gave no matrix (#1293). The
//! view maps each case to its own catalog message; only the path and the
//! system's text are user content.

use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartsReadError {
    /// The project names no root sheet.
    NoRootSheet,
    /// The root sheet could not be read.
    RootUnreadable(PathBuf),
    /// The project has repeated sheets and its saved channel naming cannot
    /// be read, so a channel part's name is unknown.
    ChannelNamingUnreadable,
    /// The background read stopped (the runtime's own text).
    Interrupted(String),
}

/// Why a read that must hold every part of the project (the board glTF
/// export's) gave no matrix: the parts read's own failure, or a sheet the
/// walk reached and could not take, whose parts would read as fitted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WholeReadError {
    Parts(PartsReadError),
    /// The sheet is there but could not be read, or may not be read here;
    /// `why` is the reader's text, e.g. "could not be read (..)".
    SheetUnreadable {
        path: PathBuf,
        why: String,
    },
    /// A parent sheet or the project names the sheet and nothing is there.
    SheetMissing(PathBuf),
    /// `parent` names the child sheet `reference`, which leaves its folder,
    /// so it is not followed.
    ReferenceRefused {
        parent: PathBuf,
        reference: String,
    },
}
