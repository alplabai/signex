//! Why a sheet or a board of a project was not read, as a command answer
//! names it. Its sentences and its JSON are in `app/unread_sheets.rs`.

use crate::app::core::unreadable_cause::UnreadableCause;

/// Why a sheet of a project was not read, as a command answer names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnreadReason {
    /// Nothing is on disk where the sheet should be.
    Missing,
    /// A sheet symbol's reference leaves its sheet's folder.
    OutsideProject,
    /// The read's guard did not allow it: in a headless or confined run, a
    /// file outside the project folder, not a regular file, or too large.
    /// Which of these it was is not known here.
    Refused,
    /// Refused because it is outside the project folder, or a link out of it.
    RefusedOutside,
    /// Refused because it is not a regular file.
    RefusedNotAFile,
    /// Refused for its size, `bytes`, over the limit of a headless run.
    OverLimit { bytes: u64 },
    /// Larger than a read takes.
    TooLarge,
    /// A folder, device or FIFO where the sheet should be.
    NotAFile,
    /// The system refused the read.
    ReadFailed,
    /// Written by a newer Signex.
    NewerFormat,
    /// The text is not a sheet this build reads, or the file has no sheet's
    /// name.
    NotASheet,
    /// The text is not a board this build reads, or the file has no board's
    /// name.
    NotABoard,
    /// The symbols of the sheet are neither in the open project nor in the
    /// project file the sheet names.
    SymbolBodiesMissing,
    /// The project folder is not bound, so nothing in it was read.
    FolderNotBound,
}

impl UnreadReason {
    /// The word a command answer carries.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::OutsideProject => "outside_project",
            Self::Refused
            | Self::RefusedOutside
            | Self::RefusedNotAFile
            | Self::OverLimit { .. } => "refused",
            Self::TooLarge => "too_large",
            Self::NotAFile => "not_a_file",
            Self::ReadFailed => "read_failed",
            Self::NewerFormat => "newer_format",
            Self::NotASheet => "not_a_sheet",
            Self::NotABoard => "not_a_board",
            Self::SymbolBodiesMissing => "symbol_bodies_missing",
            Self::FolderNotBound => "folder_not_bound",
        }
    }

    /// The reason for a sheet the reader gave `cause` for.
    pub(crate) fn of_cause(cause: Option<UnreadableCause>) -> Self {
        match cause {
            Some(UnreadableCause::NotARegularFile) => Self::NotAFile,
            Some(UnreadableCause::TooLarge) => Self::TooLarge,
            Some(UnreadableCause::NewerFormat) => Self::NewerFormat,
            Some(UnreadableCause::NotASheet) => Self::NotASheet,
            Some(UnreadableCause::Refused) => Self::Refused,
            Some(UnreadableCause::RefusedOutside) => Self::RefusedOutside,
            Some(UnreadableCause::RefusedOverLimit { bytes }) => Self::OverLimit { bytes },
            Some(UnreadableCause::ReadFailed) | None => Self::ReadFailed,
        }
    }
}
