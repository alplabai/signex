//! Where the History panel reads a document's history from: a library's own
//! files from the library, every other document through the `VersionHistory`
//! port. Each read runs on a worker.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_library::{repo_diff, repo_graph};
use signex_vcs::repository::FileDiff;
use signex_vcs::view::{DocumentVersion, HistoryAnswer, HistoryQuery};
use signex_widgets::history_graph::ChangedFile;

use super::history::{load_history, locate_in_repo, tracked_file};
use crate::app::handlers::dock::project_navigation::add_io::on_blocking_pool;
use crate::app::history_port::{HistoryLook, NoLook, look_at, unexpected};
use crate::app::project_git::folder_reached;
use crate::app::{Signex, TabKind};
use crate::panels::history::{HistoryLoad, HistoryRepoView, changed_files};

/// The source of one read of one document's history.
pub(super) enum HistorySource {
    Library,
    Port(Box<HistoryLook>),
}

/// The source for `document`, the file the panel tracks. `None` when only
/// the person in the window may look and somebody else caused the read.
pub(super) fn source_of(app: &Signex, document: &Path) -> Option<HistorySource> {
    if reads_library(app) {
        return Some(HistorySource::Library);
    }
    look_at(app, document).map(|look| HistorySource::Port(Box::new(look)))
}

/// Whether the panel's file is a library's own.
fn reads_library(app: &Signex) -> bool {
    app.history_tab().is_some_and(|tab| is_library(&tab.kind))
}

/// The list of `document` came back, so its folder is there. The library's
/// route says "no repository" for a missing folder too, and proves nothing.
pub(super) fn note_folder_reached(app: &mut Signex, document: &Path) {
    if !reads_library(app) {
        folder_reached(app, &folder_of(document));
    }
}

fn is_library(kind: &TabKind) -> bool {
    matches!(
        kind,
        TabKind::LibraryBrowser(_)
            | TabKind::ComponentEditor(_)
            | TabKind::FootprintEditor(_)
            | TabKind::SymbolEditor(_)
    )
}

/// The folder `document` lies in, which a missing folder is reported as.
pub(super) fn folder_of(document: &Path) -> PathBuf {
    document.parent().unwrap_or(document).to_path_buf()
}

impl HistorySource {
    /// The versions of `target`, newest first.
    pub(super) async fn versions(self, target: PathBuf) -> Result<HistoryLoad, String> {
        let look = match self {
            Self::Library => return on_blocking_pool(move || load_history(&target)).await,
            Self::Port(look) => look,
        };
        match look.ask(HistoryQuery::Versions).await {
            Ok(Some(HistoryAnswer::Versions(versions))) => {
                let entries = versions.into_iter().map(entry_of).collect();
                Ok(HistoryLoad::Entries(entries))
            }
            Ok(None) => Ok(HistoryLoad::NoRepo),
            Ok(Some(_)) => Err(words(unexpected())),
            Err(NoLook::FolderMissing) => Ok(HistoryLoad::FolderMissing(folder_of(&target))),
            Err(NoLook::Failed(why)) => Err(why),
        }
    }

    /// The repository graph around `target`; `None` outside a repository.
    /// The file list beside it reports a missing folder.
    pub(super) async fn graph(
        self,
        target: PathBuf,
    ) -> Result<Option<Arc<HistoryRepoView>>, String> {
        let look = match self {
            Self::Library => return on_blocking_pool(move || load_repo_view(&target)).await,
            Self::Port(look) => look,
        };
        let graph = match look.ask(HistoryQuery::Graph).await {
            Ok(Some(HistoryAnswer::Graph(graph))) => graph,
            Ok(None) | Err(NoLook::FolderMissing) => return Ok(None),
            Ok(Some(_)) => return Err(words(unexpected())),
            Err(NoLook::Failed(why)) => return Err(why),
        };
        let root = (target.ancestors().nth(graph.levels_up))
            .ok_or_else(|| words(unexpected()))?
            .to_path_buf();
        let view = HistoryRepoView::from_snapshot(root, graph.document, graph.snapshot);
        Ok(Some(Arc::new(view)))
    }

    /// The files `revision` changed in the repository at `root`.
    pub(super) async fn changes(
        self,
        root: PathBuf,
        revision: String,
    ) -> Result<Vec<ChangedFile>, NoLook> {
        let look = match self {
            Self::Library => {
                let read = on_blocking_pool(move || library_changes(root, revision));
                return read.await.map_err(NoLook::Failed);
            }
            Self::Port(look) => look,
        };
        let query = HistoryQuery::Changes { revision };
        match look.ask(query).await? {
            Some(HistoryAnswer::Changes(changes)) => Ok(changed_files(changes)),
            Some(_) => Err(unexpected()),
            None => Err(repository_gone()),
        }
    }

    /// What `revision` changed in `path`, a file of the repository at `root`.
    pub(super) async fn difference(
        self,
        root: PathBuf,
        revision: String,
        path: String,
    ) -> Result<Arc<FileDiff>, NoLook> {
        let look = match self {
            Self::Library => {
                let read = on_blocking_pool(move || library_difference(root, revision, path));
                return read.await.map_err(NoLook::Failed);
            }
            Self::Port(look) => look,
        };
        let query = HistoryQuery::Difference { revision, path };
        match look.ask(query).await? {
            Some(HistoryAnswer::Difference(diff)) => Ok(Arc::new(diff)),
            Some(_) => Err(unexpected()),
            None => Err(repository_gone()),
        }
    }
}

fn repository_gone() -> NoLook {
    NoLook::Failed("the repository is not there any more".into())
}

fn words(failure: NoLook) -> String {
    match failure {
        NoLook::FolderMissing => "the folder is not there".into(),
        NoLook::Failed(why) => why,
    }
}

fn entry_of(version: DocumentVersion) -> signex_widgets::HistoryEntry {
    signex_widgets::HistoryEntry {
        sha: version.revision,
        author_name: version.author_name,
        author_email: version.author_email,
        time: version.time,
        subject: version.subject,
    }
}

fn library_changes(root: PathBuf, sha: String) -> Result<Vec<ChangedFile>, String> {
    repo_graph::commit_file_changes(&root, &sha)
        .map(changed_files)
        .map_err(|e| e.to_string())
}

fn library_difference(root: PathBuf, sha: String, path: String) -> Result<Arc<FileDiff>, String> {
    repo_diff::commit_file_diff(&root, &sha, &path)
        .map(Arc::new)
        .map_err(|e| e.to_string())
}

/// The repository graph around `target`, `None` outside a repository.
fn load_repo_view(target: &Path) -> Result<Option<Arc<HistoryRepoView>>, String> {
    let full = tracked_file(target);
    let Some((root, rel)) = locate_in_repo(&full) else {
        return Ok(None);
    };
    let tracked = rel.to_string_lossy().replace('\\', "/");
    let snapshot = repo_graph::repo_snapshot(&root, &tracked).map_err(|e| e.to_string())?;
    Ok(Some(Arc::new(HistoryRepoView::from_snapshot(
        root, tracked, snapshot,
    ))))
}
