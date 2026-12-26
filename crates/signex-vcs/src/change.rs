//! What a person changes in a repository itself: setting one up, its commit
//! author, a new branch or tag ([`crate::VersionRecorder::change`]) and the
//! branch that is checked out ([`crate::VersionRecorder::switch`]), with what
//! a switch reads first ([`crate::VersionHistory::on_branch`]). Only the
//! person in the window is admitted to it (ADR-0006, port table).
//!
//! A repository is named by its own folder and none above it is looked for.
//! Paths inside it are relative to that folder, as the platform spells them:
//! git holds names no store key can.

use std::path::PathBuf;

use signex_io::{Failure, StoreKey};

use crate::view::Author;

/// One change of the repository at `folder`, all of it or none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepositoryChange {
    pub folder: StoreKey,
    pub change: Change,
}

/// What is changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// Start a project's repository, with its first version.
    SetUp(SetUp),
    /// Who this repository's commits are written as; `None` leaves it to the
    /// identity git has for the whole machine.
    SetAuthor(Option<Author>),
    /// A new branch at `at`, else at the checked out version, which stays
    /// checked out.
    CreateBranch {
        name: String,
        at: Option<String>,
    },
    CreateTag {
        name: String,
        revision: String,
    },
}

/// How a project's repository is started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetUp {
    /// The stem of the one project file the folder may hold.
    pub project: Option<String>,
    pub use_lfs: bool,
    /// Lines for the ignore file, besides Signex's own.
    pub gitignore: Option<String>,
    pub keep_agent_journals: bool,
    /// The first version's message.
    pub message: String,
    /// Written to the new repository too; `None` uses git's own identity.
    pub author: Option<Author>,
}

/// Why a repository was not changed. It is as it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotChanged {
    /// The repository refused it, and why.
    Failed(String),
    /// The folder cannot be reached within the scope.
    Store(Failure),
}

impl From<Failure> for NotChanged {
    fn from(failure: Failure) -> Self {
        Self::Store(failure)
    }
}

/// What became of one change.
pub type RepositoryChangeOutcome = Result<(), NotChanged>;

/// The branch a switch goes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BranchTarget {
    Local(String),
    /// `origin/feature`: switches to the local `feature`, created to track
    /// it when there is none.
    Remote(String),
}

/// A switch of the files and the checked out branch of `repository`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchSwitch {
    pub repository: StoreKey,
    pub target: BranchTarget,
    /// Paths the caller holds in memory without watching the disk: a switch
    /// that would change one, or a file below one, is refused. An empty path
    /// holds every file.
    pub held: Vec<PathBuf>,
}

/// The local branch now checked out, or why none was.
pub type SwitchOutcome = Result<String, SwitchRefusal>;

/// Why a branch switch did not happen. The project and the working tree are
/// as they were, except after [`SwitchRefusal::NotRestored`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SwitchRefusal {
    /// No branch of that name.
    UnknownBranch,
    /// No commit yet, so there is nothing to switch from.
    NoCommits,
    /// A file the app holds in memory without watching it differs on the
    /// target branch (an open library or primitive); its path.
    HeldFileDiffers(String),
    /// The target branch has no readable project file for the open project;
    /// its path.
    ProjectFileUnreadable(String),
    /// A Git LFS file's content is not in `.git/lfs/objects`; its path.
    LfsContentMissing(String),
    /// A Git LFS path on the target branch would write outside the working
    /// tree, into `.git` or through a link; its path.
    UnsafePath(String),
    /// A file changed since its last commit, or an ignored file, would be
    /// overwritten.
    WouldOverwrite,
    /// The switch failed and putting the tree back failed too: these paths
    /// may hold the other branch's content, or are still in the switch folder.
    NotRestored(Vec<String>),
    /// git failed, or the switch was not made at all; the reason.
    Failed(String),
}

/// One question about `target` in `repository`, before a switch to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchRead {
    pub repository: StoreKey,
    pub target: BranchTarget,
    pub query: BranchQuery,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BranchQuery {
    /// The paths a switch would change.
    ChangedPaths,
    /// What the branch holds at this path.
    File(PathBuf),
}

/// The answer to the [`BranchQuery`] of the same name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BranchAnswer {
    ChangedPaths(Vec<PathBuf>),
    /// `None` when the branch lacks it.
    File(Option<Vec<u8>>),
}

/// The answer, or why a switch to that branch could not be made either.
pub type BranchReadOutcome = Result<BranchAnswer, SwitchRefusal>;
