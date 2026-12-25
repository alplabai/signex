//! What the History view and the Project tab ask of design history: the
//! repository a document lies in, found from the document's folder upwards.
//! Its root need not be bound, so the document is opened by its path, after
//! the check that the scope's read confine holds it. Only reads: nothing is
//! written, created or checked out.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use signex_io::{EffectScope, Failure};
use signex_library::adapter::{HistoryEntry, LibraryError};
use signex_library::adapters::local_git::project_repo::read_repo_facts;
use signex_library::git_identity::identity_for_default_config;
use signex_library::repo_diff::commit_file_diff;
use signex_library::repo_graph::{commit_file_changes, repo_snapshot};
use signex_vcs::VersionFailure;
use signex_vcs::view::{
    Author, DocumentVersion, HistoryAnswer, HistoryQuery, HistoryRead, HistoryViewOutcome,
    RepositoryGraph,
};

use crate::scoped_fs::path_of;

/// How many folders above a document are looked through for its repository.
const MAX_LEVELS_UP: usize = 12;

/// Where a document lies in the repository that keeps it.
struct Kept {
    root: PathBuf,
    levels_up: usize,
    /// Relative to `root`.
    document: PathBuf,
}

pub(crate) fn answer(scope: &EffectScope, read: &HistoryRead) -> HistoryViewOutcome {
    let granted = scope.confine().read();
    if !granted.iter().any(|root| read.document.starts_with(root)) {
        return Err(Failure::RefusedReference.into());
    }
    let document = path_of(&read.document).ok_or(Failure::UnsupportedKey)?;
    match &read.query {
        HistoryQuery::NewAuthor => Ok(Some(HistoryAnswer::NewAuthor(new_author()))),
        HistoryQuery::Facts => unless_missing(&document, facts(&document)),
        query => {
            let folder = document.parent().ok_or(Failure::UnsupportedKey)?;
            unless_missing(folder, kept_answer(&document, query))
        }
    }
}

/// `outcome`, unless it found nothing and `folder` itself is not there.
fn unless_missing(folder: &Path, outcome: HistoryViewOutcome) -> HistoryViewOutcome {
    if let Ok(Some(_)) = outcome {
        return outcome;
    }
    match std::fs::metadata(folder) {
        Err(error) if error.kind() == ErrorKind::NotFound => Err(VersionFailure::FolderMissing),
        _ => outcome,
    }
}

fn facts(folder: &Path) -> HistoryViewOutcome {
    if !has_repository(folder)? {
        return Ok(None);
    }
    let facts = read_repo_facts(folder).map_err(|error| failed(&error))?;
    Ok(Some(HistoryAnswer::Facts(facts)))
}

/// The answer from the repository that keeps `document`.
fn kept_answer(document: &Path, query: &HistoryQuery) -> HistoryViewOutcome {
    let Some(kept) = keeper_of(document)? else {
        return Ok(None);
    };
    let answer = match query {
        HistoryQuery::Versions => versions(&kept),
        HistoryQuery::Graph => graph(kept),
        HistoryQuery::Changes { revision } => {
            commit_file_changes(&kept.root, revision).map(HistoryAnswer::Changes)
        }
        HistoryQuery::Difference { revision, path } => {
            commit_file_diff(&kept.root, revision, path).map(HistoryAnswer::Difference)
        }
        HistoryQuery::Facts | HistoryQuery::NewAuthor => return Ok(None),
    };
    answer.map(Some).map_err(|error| failed(&error))
}

/// The nearest repository at or above the folder `document` lies in. Its own
/// folder that cannot be looked into is a failed read; one further up only
/// ends as no repository, for a person need not have a right to it.
fn keeper_of(document: &Path) -> Result<Option<Kept>, VersionFailure> {
    let mut unread = None;
    let above = document.ancestors().enumerate().skip(1);
    for (levels_up, root) in above.take(MAX_LEVELS_UP) {
        match has_repository(root) {
            Ok(true) => return Ok(kept_in(root, levels_up, document)),
            Err(failure) if levels_up == 1 => unread = Some(failure),
            Ok(false) | Err(_) => {}
        }
    }
    unread.map_or(Ok(None), Err)
}

fn kept_in(root: &Path, levels_up: usize, document: &Path) -> Option<Kept> {
    Some(Kept {
        document: document.strip_prefix(root).ok()?.to_path_buf(),
        root: root.to_path_buf(),
        levels_up,
    })
}

fn has_repository(folder: &Path) -> Result<bool, VersionFailure> {
    let marker = folder.join(".git").try_exists();
    marker.map_err(|error| Failure::Io(error.to_string()).into())
}

fn versions(kept: &Kept) -> Result<HistoryAnswer, LibraryError> {
    let entries = signex_library::project_file_history(&kept.root, &kept.document)?;
    let versions = entries.into_iter().map(version_of).collect();
    Ok(HistoryAnswer::Versions(versions))
}

fn version_of(entry: HistoryEntry) -> DocumentVersion {
    DocumentVersion {
        revision: entry.sha,
        author_name: entry.author_name,
        author_email: entry.author_email,
        time: entry.time,
        subject: entry.subject,
    }
}

fn graph(kept: Kept) -> Result<HistoryAnswer, LibraryError> {
    let document = kept.document.to_string_lossy().replace('\\', "/");
    Ok(HistoryAnswer::Graph(RepositoryGraph {
        levels_up: kept.levels_up,
        snapshot: repo_snapshot(&kept.root, &document)?,
        document,
    }))
}

fn new_author() -> Option<Author> {
    let (name, email) = identity_for_default_config().ok()?;
    Some(Author { name, email })
}

/// The library's own words, which the History panel shows.
fn failed(error: &LibraryError) -> VersionFailure {
    Failure::Io(error.to_string()).into()
}
