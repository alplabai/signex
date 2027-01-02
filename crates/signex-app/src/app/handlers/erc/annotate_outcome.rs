//! How a project-wide numbering run ended, as its caller is told: what it
//! left out and why, or why it changed nothing. The run returns it beside its
//! task; nothing of it is kept on the app.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::annotate::read_only_sheets;
use crate::app::Signex;
use crate::app::project_sheets::ProjectSheetSet;

/// Why a run left a sheet as it was, as a command answer names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SkipReason {
    /// Written by a newer Signex, so this build does not change it.
    ReadOnly,
    /// An extension holds it.
    Leased,
    /// Closed, with a restore, a read or a save of it still running.
    Busy,
    /// The numbering of the sheet failed; Messages has the error.
    Failed,
}

impl SkipReason {
    fn as_str(self) -> &'static str {
        match self {
            Self::ReadOnly => "read_only",
            Self::Leased => "leased",
            Self::Busy => "busy",
            Self::Failed => "failed",
        }
    }
}

/// A sheet of the run that was read and left as it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SkippedSheet {
    pub path: PathBuf,
    pub reason: SkipReason,
}

impl SkippedSheet {
    pub(super) fn new(path: &Path, reason: SkipReason) -> Self {
        Self {
            path: path.to_path_buf(),
            reason,
        }
    }

    /// `{"path", "reason"}`, the shape of an `unread_sheets` row.
    pub(super) fn to_json(&self) -> Value {
        json!({ "path": self.path.display().to_string(), "reason": self.reason.as_str() })
    }
}

/// How [`Signex::number_project`] ended.
#[derive(Debug)]
pub(super) enum RunOutcome {
    /// Nothing was changed, and this line, also in the notice, says why.
    Refused(String),
    /// A sheet failed and the run was taken back; the line names the sheet,
    /// the reason and any sheet that could not be taken back.
    RolledBack(String),
    /// It went through. `notice` is the line that names the sheets it cannot
    /// edit.
    Ran {
        skipped: Vec<SkippedSheet>,
        notice: Option<String>,
    },
}

/// The sheets of a project a bulk pass may not edit, kept apart by why.
#[derive(Debug, Default)]
pub(super) struct HeldSheets {
    pub read_only: BTreeSet<PathBuf>,
    /// Held by an extension, and not read-only as well.
    pub leased: BTreeSet<PathBuf>,
}

impl HeldSheets {
    pub(super) fn of(app: &Signex, set: &ProjectSheetSet) -> Self {
        let read_only = read_only_sheets(&app.document_state, set);
        let mut leased = app.leased_sheets(set.sheets.keys());
        leased.retain(|path| !read_only.contains(path));
        Self { read_only, leased }
    }

    /// Without the sheets the person unticked: the run was not over them, so
    /// it did not skip them.
    pub(super) fn without(&self, unticked: &BTreeSet<PathBuf>) -> Self {
        Self {
            read_only: self.read_only.difference(unticked).cloned().collect(),
            leased: self.leased.difference(unticked).cloned().collect(),
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.read_only.is_empty() && self.leased.is_empty()
    }

    pub(super) fn contains(&self, path: &Path) -> bool {
        self.reason(path).is_some()
    }

    pub(super) fn reason(&self, path: &Path) -> Option<SkipReason> {
        if self.read_only.contains(path) {
            Some(SkipReason::ReadOnly)
        } else if self.leased.contains(path) {
            Some(SkipReason::Leased)
        } else {
            None
        }
    }
}
