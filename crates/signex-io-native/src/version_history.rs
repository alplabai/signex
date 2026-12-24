//! The native [`VersionHistory`]: a document of a root bound in [`ScopedFs`]
//! at one commit of the git repository that root holds. A root without a
//! repository gets none, and nothing is checked out.

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use git2::{ErrorCode, Oid, Repository};
use signex_io::{EffectScope, Failure, Reply};
use signex_vcs::{VersionFailure, VersionHistory, VersionRead, VersionReadOutcome};

use crate::ScopedFs;
use crate::scoped_fs::failure_of;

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
        // Git opens the root by its path: refuse one that is no longer the
        // folder bound, and a document a link leads out of it.
        let document = scoped.path();
        scoped.root().probe(document).map_err(failure_of)?;
        let names_below = read.document.names().len() - scoped.root_key().names().len();
        let root = (document.ancestors().nth(names_below)).ok_or(Failure::RefusedReference)?;
        let below = (document.strip_prefix(root)).map_err(|_| Failure::RefusedReference)?;

        in_time(read.deadline)?;
        let repository = Repository::open(root)
            .map_err(|error| VersionFailure::NoHistory(error.message().to_owned()))?;
        in_time(read.deadline)?;
        bytes_at(&repository, below, &read.revision)
    }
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
}
