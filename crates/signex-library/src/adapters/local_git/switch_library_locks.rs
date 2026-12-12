//! The library write locks a branch switch holds (#3826).
//!
//! A library save holds its library's write lock across reload, edit, write
//! and commit. A switch that rewrote the library's files under the commit
//! lock alone could land between that save's reload and its write, and the
//! save would then write the old branch's rows onto the new branch. So the
//! switch first takes the write lock of every library whose files differ
//! between the two branches, in lock-path order, and only then the commit
//! lock (see the lock order in `write_lock`).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::branch_switch::failed;
use super::project_repo::SwitchRefusal;
use crate::io_ports::LibraryLocks;
use crate::repo_branches::{BranchTarget, target_commit};

/// The write locks a switch holds, and the trees they were chosen from.
pub(crate) struct LockedLibraries<H> {
    _held: Vec<H>,
    /// The trees of HEAD and of the target the changed libraries were read
    /// from; zero when one could not be resolved (the switch then refuses on
    /// its own).
    pub(crate) trees: (git2::Oid, git2::Oid),
}

/// Take the write lock of every library whose files differ between HEAD and
/// `target`. A lock still held by another writer after the usual wait refuses
/// the switch. What cannot be resolved here is left to the switch to report.
pub(crate) fn lock_changed_libraries<L: LibraryLocks>(
    repo: &git2::Repository,
    target: &BranchTarget,
    locks: &L,
) -> Result<LockedLibraries<L::Held>, SwitchRefusal> {
    let unresolved = || LockedLibraries {
        _held: Vec::new(),
        trees: (git2::Oid::ZERO_SHA1, git2::Oid::ZERO_SHA1),
    };
    let Some(workdir) = repo.workdir() else {
        return Ok(unresolved());
    };
    let Ok(commit) = target_commit(repo, target) else {
        return Ok(unresolved());
    };
    let Ok(from) = repo.head().and_then(|head| head.peel_to_tree()) else {
        return Ok(unresolved());
    };
    let to = commit.tree().map_err(|e| failed("git tree", e))?;
    let diff = repo
        .diff_tree_to_tree(Some(&from), Some(&to), None)
        .map_err(|e| failed("git diff", e))?;
    let changed = diff
        .deltas()
        .filter_map(|delta| delta.new_file().path().or(delta.old_file().path()))
        .map(|rel| workdir.join(rel));
    let mut held = Vec::new();
    for library in changed_libraries(workdir, changed, locks) {
        let lock = locks
            .hold(&library)
            .map_err(|e| SwitchRefusal::Failed(e.to_string()))?;
        held.push(lock);
    }
    Ok(LockedLibraries {
        _held: held,
        trees: (from.id(), to.id()),
    })
}

/// The libraries inside `workdir` that hold one of `files`, once per lock
/// and in lock-path order, so two switches never wait on each other's
/// libraries crosswise. A library found above the working tree is not the
/// switch's to lock.
fn changed_libraries(
    workdir: &Path,
    files: impl Iterator<Item = PathBuf>,
    locks: &impl LibraryLocks,
) -> Vec<PathBuf> {
    // A file's library depends only on its folder: ask once per folder.
    let mut folders = BTreeSet::new();
    let mut libraries: Vec<(PathBuf, PathBuf)> = Vec::new();
    for file in files {
        if !folders.insert(file.parent().map(Path::to_path_buf)) {
            continue;
        }
        let library = locks
            .library_of(&file)
            .filter(|library| library.starts_with(workdir));
        if let Some(library) = library {
            libraries.push((locks.lock_path(&library), library));
        }
    }
    libraries.sort();
    libraries.dedup_by(|a, b| a.0 == b.0);
    libraries.into_iter().map(|(_, library)| library).collect()
}

#[cfg(test)]
#[path = "switch_library_locks_tests.rs"]
mod tests;
