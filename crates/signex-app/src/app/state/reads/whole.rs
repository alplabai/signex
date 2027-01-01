//! Whether a query that reads its project in one go, open documents from
//! memory and files from disk together, may start, and whether what it read
//! is still of one state when its work lands. The shell
//! (`command/queries/whole_read.rs`) runs the work, waits and reads again.

use std::path::{Path, PathBuf};

use super::{ReadRevision, Settled, lies_under};
use crate::app::state::{DocumentState, LoadedProject, ProjectId};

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

impl WholeRead {
    /// All of the open `project`.
    pub(crate) fn of_project(project: &LoadedProject, reads: ProjectReads) -> Self {
        let scope = ReadScope::Project {
            id: project.id,
            file: project.path.clone(),
        };
        Self { scope, reads }
    }
}

/// What one step took of a project, kept until a later step writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProjectTaken {
    pub(crate) read: WholeRead,
    at: ReadRevision,
    /// Whether the project was of one state then.
    is_whole: bool,
}

impl ProjectTaken {
    /// Whether it was of one state and [`DocumentState::still_holds`].
    pub(crate) fn still_holds(&self, docs: &DocumentState) -> bool {
        self.is_whole && docs.still_holds(&self.read, self.at)
    }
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

    /// What work over the project of the document at `path` reads in one go;
    /// `path` itself, with the sheets under it, when it is in no project.
    pub(crate) fn whole_read_of(&self, path: &Path, reads: ProjectReads) -> WholeRead {
        match self.document_project(path) {
            Some(project) => WholeRead::of_project(project, reads),
            None => WholeRead {
                scope: ReadScope::Sheet(path.to_path_buf()),
                reads,
            },
        }
    }

    /// `read`, as this step takes it.
    pub(crate) fn project_taken(&self, read: WholeRead) -> ProjectTaken {
        ProjectTaken {
            is_whole: self.whole_read_settled(&read) == Some(Settled::Yes),
            read,
            at: self.read_revision(),
        }
    }

    /// The open project `read` is about; `None` for a sheet of no project.
    pub(crate) fn project_of_read(&self, read: &WholeRead) -> Option<&LoadedProject> {
        match &read.scope {
            ReadScope::Project { id, file } => self.project_read(*id, file),
            ReadScope::Sheet(_) => None,
        }
    }

    /// Whether files made from what `read` took at `taken_at` may still be
    /// written: no branch switch started and no open document of its project
    /// was read again since, and neither runs now. Unlike for
    /// [`Self::accepts`], a document saved, opened or closed meanwhile does
    /// not count: a long export would start again for every save. What was
    /// taken before its project closed stands.
    pub(crate) fn still_holds(&self, read: &WholeRead, taken_at: ReadRevision) -> bool {
        let mut reloaded = self.disk_poll.reloaded_since(taken_at.reloads);
        let is_replaced =
            self.switched_since(taken_at) || reloaded.any(|path| self.is_part_of(path, read));
        !is_replaced && matches!(self.whole_read_settled(read), None | Some(Settled::Yes))
    }

    /// The document `read` has to wait for: an open one of its project that is
    /// being read again, else the project file.
    pub(crate) fn waited_for(&self, read: &WholeRead) -> PathBuf {
        let reloading = self.disk_poll.reloading();
        let waited = reloading.filter(|path| self.is_part_of(path, read)).min();
        waited.unwrap_or_else(|| read.file()).to_path_buf()
    }

    /// Whether the document at `path` is in the folder or the project of
    /// `read`.
    fn is_part_of(&self, path: &Path, read: &WholeRead) -> bool {
        lies_under(read.folder(), path)
            || (self.document_project(path)).is_some_and(|owner| owner.path == read.file())
    }
}
