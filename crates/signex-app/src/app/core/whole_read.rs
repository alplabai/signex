//! What a query that joins the open documents of a project with its files
//! reads in one go, and the state it was taken in (#4445). Whether that state
//! still holds is said by `state/reads/whole.rs`.

use std::path::{Path, PathBuf};

use crate::app::core::loaded_project::LoadedProject;
use crate::app::core::project_id::ProjectId;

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ReadScope {
    /// The open project `id`, or the one opened since from the same `file`.
    Project { id: ProjectId, file: PathBuf },
    /// This sheet of no open project, with the sheets under it.
    Sheet(PathBuf),
    /// This open document alone, whatever state the others are in.
    Document(PathBuf),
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

    /// Only the open document at `path`: work that changes it and needs no
    /// other document of its project.
    pub(crate) fn of_document(path: &Path) -> Self {
        Self {
            scope: ReadScope::Document(path.to_path_buf()),
            reads: ProjectReads::Sheets,
        }
    }

    /// The project file, or the sheet that is in no project or read alone.
    pub(crate) fn file(&self) -> &Path {
        match &self.scope {
            ReadScope::Project { file, .. }
            | ReadScope::Sheet(file)
            | ReadScope::Document(file) => file,
        }
    }

    /// The folder whose files it reads.
    pub(crate) fn folder(&self) -> &Path {
        let file = self.file();
        file.parent().unwrap_or(file)
    }
}

/// Which state of the open documents and their files a query reads. It moves
/// when a document is opened, reloaded, saved or closed, when a file or a
/// folder is renamed, moved or deleted, when the reload of a document starts,
/// and when a branch switch starts or lands. An edit does not move it: an open
/// sheet is taken as it is held when the answer is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReadRevision {
    documents: u64,
    branch_switches: u64,
    reloads: u64,
    /// The sheet content count when a branch switch last changed files.
    files_changed_at: u64,
}

impl ReadRevision {
    /// The counts as `DocumentState::read_revision` takes them.
    pub(crate) fn new(
        documents: u64,
        branch_switches: u64,
        reloads: u64,
        files_changed_at: u64,
    ) -> Self {
        Self {
            documents,
            branch_switches,
            reloads,
            files_changed_at,
        }
    }

    pub(crate) fn branch_switches(self) -> u64 {
        self.branch_switches
    }

    pub(crate) fn reloads(self) -> u64 {
        self.reloads
    }

    pub(crate) fn files_changed_at(self) -> u64 {
        self.files_changed_at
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
    /// `read`, taken in the state `at`; `is_whole`: the project was of one
    /// state then. Only `DocumentState::project_taken` calls this: it works
    /// out `is_whole` from the documents.
    pub(crate) fn new(read: WholeRead, at: ReadRevision, is_whole: bool) -> Self {
        Self { read, at, is_whole }
    }

    /// The state it was taken in.
    pub(crate) fn taken_at(&self) -> ReadRevision {
        self.at
    }

    /// Whether the project was of one state when it was taken.
    pub(crate) fn is_whole(&self) -> bool {
        self.is_whole
    }
}
