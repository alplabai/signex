//! Whether a query that reads its project in one go, open documents from
//! memory and files from disk together, may start, and whether what it read
//! is still of one state when its work lands. The shell
//! (`command/queries/whole_read.rs`) runs the work, waits and reads again.

use std::path::{Path, PathBuf};

use super::{ReadRevision, Settled};
use crate::app::state::{DocumentState, ProjectId};

/// Which open documents a query of the shell joins with files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProjectReads {
    /// None: it reads files only, so an open document that is behind them
    /// does not hold it back.
    Files,
    /// The open sheets.
    Sheets,
    /// The open sheets and boards.
    SheetsAndBoards,
}

/// What a query reads in one go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WholeRead {
    pub(crate) scope: ReadScope,
    pub(crate) reads: ProjectReads,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ReadScope {
    /// The open project `id`, or the one opened since from the same `file`.
    Project { id: ProjectId, file: PathBuf },
    /// This sheet of no open project, with the sheets under it.
    Sheet(PathBuf),
}

impl WholeRead {
    /// The project file, or the sheet that is in no project.
    pub(crate) fn file(&self) -> &Path {
        match &self.scope {
            ReadScope::Project { file, .. } | ReadScope::Sheet(file) => file,
        }
    }

    /// The folder whose files it reads.
    pub(crate) fn folder(&self) -> &Path {
        let file = self.file();
        file.parent().unwrap_or(file)
    }
}

impl DocumentState {
    /// Whether `read` may start now; `None` when its project is closed.
    pub(crate) fn whole_read_settled(&self, read: &WholeRead) -> Option<Settled> {
        let project = match &read.scope {
            ReadScope::Project { id, file } => Some(self.project_read(*id, file)?.id),
            ReadScope::Sheet(_) => None,
        };
        Some(self.settled_over(read.file(), project, read.reads))
    }

    /// Whether what `read` brought is of one state, the one the documents and
    /// files are in now: nothing changed since `taken_at`, and nothing is
    /// changing. Without a yes it is neither answered nor kept.
    pub(crate) fn accepts(&self, read: &WholeRead, taken_at: ReadRevision) -> bool {
        self.read_revision() == taken_at && self.whole_read_settled(read) == Some(Settled::Yes)
    }
}
