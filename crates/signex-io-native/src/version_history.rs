//! The native [`VersionHistory`]: a document of a root bound in [`ScopedFs`]
//! at one commit of the git repository that root holds, and when it was last
//! committed there. A root without a repository gets none, and nothing is
//! checked out. What the History view asks is in `history_view`, what a branch
//! switch asks in `repository_change`; neither needs a bound root.

use std::path::Path;
use std::sync::Arc;
use std::time::{Instant, SystemTime};

use git2::{ErrorCode, Oid, Repository};
use signex_io::{EffectScope, Failure, Reply, StoreKey};
use signex_library::adapters::local_git_project::LocalGitProjectAdapter;
use signex_vcs::change::{BranchRead, BranchReadOutcome};
use signex_vcs::view::{HistoryRead, HistoryViewOutcome};
use signex_vcs::{
    LastRecordedOutcome, VersionFailure, VersionHistory, VersionRead, VersionReadOutcome,
};

use crate::scoped_fs::failure_of;
use crate::{Scoped, ScopedFs, history_view, repository_change};

/// The native version history: the repositories at the roots of `fs`.
#[derive(Debug, Clone)]
pub struct NativeVersionHistory {
    fs: Arc<ScopedFs>,
}

impl NativeVersionHistory {
    pub fn new(fs: Arc<ScopedFs>) -> Self {
        Self { fs }
    }

    fn read_now(&self, scope: &EffectScope, read: &VersionRead) -> VersionReadOutcome {
        let scoped = self.fs.for_read(scope, &read.document)?;
        let (root, below) = root_and_below(&scoped, &read.document)?;

        in_time(read.deadline)?;
        let repository = Repository::open(root)
            .map_err(|error| VersionFailure::NoHistory(error.message().to_owned()))?;
        in_time(read.deadline)?;
        bytes_at(&repository, below, &read.revision)
    }

    fn last_recorded_now(&self, scope: &EffectScope, document: &StoreKey) -> LastRecordedOutcome {
        let scoped = self.fs.for_read(scope, document)?;
        let (root, below) = root_and_below(&scoped, document)?;
        // The library's adapter starts a repository where there is none.
        if !root.join(".git").exists() {
            return Ok(None);
        }
        let repository = LocalGitProjectAdapter::open_or_init(root.to_path_buf())
            .map_err(|error| VersionFailure::NoHistory(error.to_string()))?;
        let at = (repository.last_commit_time_for(below))
            .map_err(|error| Failure::Io(error.to_string()))?;
        Ok(at.map(SystemTime::from))
    }
}

/// The root `scoped` holds and the path of its `key` below it. Git opens the
/// root by its path, so a root that is no longer the folder bound, and a key
/// a link leads out of it, are refused.
pub(crate) fn root_and_below<'s>(
    scoped: &'s Scoped,
    key: &StoreKey,
) -> Result<(&'s Path, &'s Path), Failure> {
    let path = scoped.path();
    scoped.root().probe(path).map_err(failure_of)?;
    let names_below = key.names().len() - scoped.root_key().names().len();
    let root = (path.ancestors().nth(names_below)).ok_or(Failure::RefusedReference)?;
    let below = (path.strip_prefix(root)).map_err(|_| Failure::RefusedReference)?;
    Ok((root, below))
}

/// The bytes `document` held at the commit `revision` of `repository`.
fn bytes_at(repository: &Repository, document: &Path, revision: &str) -> VersionReadOutcome {
    let commit = Oid::from_str(revision).map_err(|error| unknown(&error))?;
    let commit = (repository.find_commit(commit))
        .map_err(|error| missing_or_failed(&error, unknown(&error)))?;
    let tree = commit.tree().map_err(|error| failed(&error))?;
    let entry = (tree.get_path(document))
        .map_err(|error| missing_or_failed(&error, VersionFailure::NotInRevision))?;
    let object = entry
        .to_object(repository)
        .map_err(|error| failed(&error))?;
    let blob = object.as_blob().ok_or(VersionFailure::NotInRevision)?;
    Ok(blob.content().to_vec())
}

fn unknown(error: &git2::Error) -> VersionFailure {
    VersionFailure::UnknownRevision(error.message().to_owned())
}

/// `missing` when git found nothing, else the failure git names.
fn missing_or_failed(error: &git2::Error, missing: VersionFailure) -> VersionFailure {
    if error.code() == ErrorCode::NotFound {
        missing
    } else {
        failed(error)
    }
}

fn failed(error: &git2::Error) -> VersionFailure {
    Failure::Io(error.message().to_owned()).into()
}

fn in_time(deadline: Instant) -> Result<(), Failure> {
    if Instant::now() < deadline {
        Ok(())
    } else {
        Err(Failure::TimedOut)
    }
}

impl VersionHistory for NativeVersionHistory {
    fn read(&self, scope: &EffectScope, read: VersionRead, reply: Reply<VersionReadOutcome>) {
        reply.send(self.read_now(scope, &read));
    }

    fn last_recorded(
        &self,
        scope: &EffectScope,
        document: StoreKey,
        reply: Reply<LastRecordedOutcome>,
    ) {
        reply.send(self.last_recorded_now(scope, &document));
    }

    fn view(&self, scope: &EffectScope, read: HistoryRead, reply: Reply<HistoryViewOutcome>) {
        reply.send(history_view::answer(scope, &read));
    }

    fn on_branch(&self, scope: &EffectScope, read: BranchRead, reply: Reply<BranchReadOutcome>) {
        reply.send(repository_change::on_branch(scope, &read));
    }
}
