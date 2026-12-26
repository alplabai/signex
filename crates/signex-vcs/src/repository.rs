//! What a repository holds, as the readers of `signex-library` return it and
//! the History view shows it. Values only: nothing here reads anything.

use chrono::{DateTime, Utc};

/// One commit of the repository graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoCommit {
    pub sha: String,
    /// First parent first.
    pub parents: Vec<String>,
    pub author_name: String,
    pub author_email: String,
    pub time: DateTime<Utc>,
    pub subject: String,
    /// Reachable from HEAD.
    pub on_head: bool,
    /// Changed the file the snapshot was taken for.
    pub touches_file: bool,
    /// Holds that file, so it can be restored from this commit.
    pub has_file: bool,
}

/// What a ref tip is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepoRefKind {
    Branch { is_current: bool },
    Tag,
}

/// A branch or tag and the commit it points at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoRefTip {
    pub sha: String,
    /// Short name: `main`, `origin/main`, `v1.0`.
    pub name: String,
    pub kind: RepoRefKind,
}

/// One row of the branch switcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoBranch {
    /// Short name: `main`, `origin/main`.
    pub name: String,
    pub is_remote: bool,
    pub is_current: bool,
    /// Commits on this branch that HEAD lacks.
    pub ahead: usize,
    /// Commits on HEAD that this branch lacks.
    pub behind: usize,
}

/// The repository as the History panel shows it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RepoSnapshot {
    pub commits: Vec<RepoCommit>,
    pub tips: Vec<RepoRefTip>,
    pub branches: Vec<RepoBranch>,
    /// `None` on a detached or unborn HEAD.
    pub current_branch: Option<String>,
    pub head_sha: Option<String>,
}

/// How a commit changed a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepoFileChangeKind {
    Modified,
    Added,
    Deleted,
}

/// One changed file of a commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoFileChange {
    pub kind: RepoFileChangeKind,
    /// Relative to the repository root, forward slashes.
    pub path: String,
}

/// Most lines one diff carries; the rest is cut and the diff says so.
pub const MAX_DIFF_LINES: usize = 2000;

/// What a line of a diff is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffLineKind {
    Context,
    Added,
    Removed,
}

/// One line of a diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffLineKind,
    /// Its number in the parent's file; `None` for an added line.
    pub old_line: Option<u32>,
    /// Its number in the commit's file; `None` for a removed line.
    pub new_line: Option<u32>,
    /// The line without its line ending.
    pub text: String,
}

/// A run of changed lines with their context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffHunk {
    pub old_start: u32,
    pub new_start: u32,
    pub lines: Vec<DiffLine>,
}

/// What can be shown of the file's change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileDiffBody {
    /// No hunks: the commit changed no line of the file.
    Text {
        hunks: Vec<DiffHunk>,
        /// More than [`MAX_DIFF_LINES`] lines; the rest is not listed.
        truncated: bool,
    },
    /// Not text, so there are no lines to compare.
    Binary,
}

/// The change a commit made to one file against its first parent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDiff {
    /// Relative to the repository root, forward slashes.
    pub path: String,
    pub added: usize,
    pub removed: usize,
    pub body: FileDiffBody,
    /// The two sides differ only inside an embedded model's data, in a way
    /// its summary line does not show (the same inflated bytes), so `body`
    /// is the plain diff of the file (#3109).
    pub inside_model_data: bool,
}

/// One local branch, counted against the branch checked out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchFacts {
    pub name: String,
    pub is_current: bool,
    /// Commits on this branch the current one lacks.
    pub ahead: usize,
    /// Commits on the current branch this one lacks.
    pub behind: usize,
}

/// The newest commit of the branch checked out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastCommit {
    pub short_sha: String,
    pub subject: String,
    /// Commit time, in seconds since the Unix epoch.
    pub seconds: i64,
}

/// A project repository as last read.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RepoFacts {
    /// The branch checked out; `None` on a detached HEAD.
    pub branch: Option<String>,
    /// Local branches by name. An unborn current branch is listed too.
    pub branches: Vec<BranchFacts>,
    /// `None` before the first commit.
    pub last_commit: Option<LastCommit>,
    /// `Name <email>` commits are written as; `None` when git has no
    /// identity for this repository.
    pub author: Option<String>,
}
