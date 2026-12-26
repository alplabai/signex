//! What the History view and the Project tab ask of design history
//! ([`crate::VersionHistory::view`]). Only the person in the window is
//! admitted to it (ADR-0006, port table).

use chrono::{DateTime, Utc};
use signex_io::StoreKey;

use crate::VersionFailure;
use crate::repository::{FileDiff, RepoFacts, RepoFileChange, RepoSnapshot};

/// One question about the history `document` is kept in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryRead {
    pub document: StoreKey,
    pub query: HistoryQuery,
}

/// What is asked of a document's history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryQuery {
    /// The document's newest versions.
    Versions,
    /// The graph of the repository the document lies in.
    Graph,
    /// The files one revision changed.
    Changes { revision: String },
    /// What one revision changed in one file, named relative to the
    /// repository with forward slashes.
    Difference { revision: String, path: String },
    /// The document is a folder: the repository started in that very
    /// folder, never one above it.
    Facts,
    /// Who a new repository in the document's folder would commit as. No
    /// repository is read.
    NewAuthor,
}

/// The answer to the [`HistoryQuery`] of the same name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryAnswer {
    /// Newest first; empty before the first one.
    Versions(Vec<DocumentVersion>),
    Graph(RepositoryGraph),
    Changes(Vec<RepoFileChange>),
    Difference(FileDiff),
    Facts(RepoFacts),
    /// `None` when git has no name or no email.
    NewAuthor(Option<Author>),
}

/// The answer, `None` when the document lies in no repository, or why the
/// history could not be read.
pub type HistoryViewOutcome = Result<Option<HistoryAnswer>, VersionFailure>;

/// One recorded version of a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentVersion {
    /// The revision's id, as [`crate::VersionRead::revision`] takes it.
    pub revision: String,
    pub author_name: String,
    pub author_email: String,
    pub time: DateTime<Utc>,
    pub subject: String,
}

/// The graph of a repository and where the document lies in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepositoryGraph {
    /// How many folders up from the document the repository's own is: 1 for
    /// the folder the document lies in.
    pub levels_up: usize,
    /// The document relative to the repository, forward slashes.
    pub document: String,
    pub snapshot: RepoSnapshot,
}

/// Who commits are written as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Author {
    pub name: String,
    pub email: String,
}
