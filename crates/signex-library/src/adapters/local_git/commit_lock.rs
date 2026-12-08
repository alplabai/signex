//! One commit at a time per repository, across processes and adapters (#893).
//!
//! `git_lock` serialises the commits of one adapter instance. Two adapters
//! on the same repository (two windows, a project adapter and a library
//! adapter, another Signex process) each have their own, and race on
//! `.git/index.lock` and the branch ref. libgit2 reports the loser as a
//! failed commit. This advisory file lock, in the repository's git directory
//! beside the library write locks, makes every commit path in this module
//! take its turn. The OS drops it when the holder exits.
//!
//! It is the innermost lock of a write, held for one commit and never while
//! waiting for another lock; the order is documented in `write_lock`.
//! Committers queue for it as writers do for the write lock (`write_lock`,
//! "Fairness"): a committer in a loop could otherwise starve a waiter, the
//! likely cause of #3671. A long hold (`retry_on_git_lock` waits up to 5 s
//! under this lock) remains possible; the taken and released events at
//! debug level show it. The full lock port is #3696.

use std::fs::File;
use std::path::{Path, PathBuf};

use super::write_lock::{Fair, WRITE_LOCK_WAIT, queue_path, take_fair};

/// Held while one commit is made; released on drop.
#[must_use = "the lock is released as soon as this is dropped"]
pub(super) struct CommitLock {
    _file: File,
    path: PathBuf,
}

impl Drop for CommitLock {
    fn drop(&mut self) {
        tracing::debug!(
            target: "signex::library",
            lock = %self.path.display(),
            "repository commit lock released"
        );
    }
}

/// Take the commit lock of the repository whose git directory is `git_dir`,
/// in turn behind the committers already waiting, waiting up to
/// [`WRITE_LOCK_WAIT`] for the queue and as long again for the lock.
/// `Ok(None)` on a filesystem that cannot lock: the commit goes ahead
/// unserialised across processes, as it did before. `Err` is the reason a
/// lock still held past the wait refuses the commit; the save it follows is
/// already on disk.
pub(super) fn lock_repo_for_commit(git_dir: &Path) -> Result<Option<CommitLock>, String> {
    let path = git_dir.join("signex").join("commit.lock");
    match take_fair(path.clone()) {
        Fair::Locked(file) => {
            tracing::debug!(
                target: "signex::library",
                lock = %path.display(),
                "repository commit lock taken"
            );
            Ok(Some(CommitLock { _file: file, path }))
        }
        Fair::Unopened(_) | Fair::Unsupported(_) => Ok(None),
        Fair::QueueTimedOut => Err(format!(
            "another Signex process is committing to this repository (lock queue {} held \
             for over {} s)",
            queue_path(&path).display(),
            WRITE_LOCK_WAIT.as_secs()
        )),
        Fair::TimedOut => Err(format!(
            "another Signex process is committing to this repository (lock {} held for \
             over {} s while this commit was next in line)",
            path.display(),
            WRITE_LOCK_WAIT.as_secs()
        )),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use super::super::write_lock::blocked_probe;
    use super::*;

    const WAITER: &str = "commit-lock-order-waiter";

    /// #3671: a committer that releases the lock and at once asks for it
    /// again takes it only after the committer already waiting for it.
    /// Without the queue the returning committer takes it first: its release
    /// and re-take leave no gap for a waiter that polls.
    #[test]
    fn a_returning_committer_waits_behind_the_one_already_waiting() {
        let dir = tempfile::tempdir().unwrap();
        let git_dir = dir.path().to_path_buf();
        let first = lock_repo_for_commit(&git_dir)
            .unwrap()
            .expect("the test filesystem can lock");
        let (order_tx, order_rx) = mpsc::channel();
        let waiter = {
            let git_dir = git_dir.clone();
            let order_tx = order_tx.clone();
            std::thread::Builder::new()
                .name(WAITER.to_owned())
                .spawn(move || {
                    let lock = lock_repo_for_commit(&git_dir).unwrap();
                    order_tx.send("waiter").unwrap();
                    drop(lock);
                })
                .unwrap()
        };
        // The waiter polls the lock only once the queue is its own.
        let deadline = Instant::now() + Duration::from_secs(10);
        while !blocked_probe::has_blocked(WAITER) {
            assert!(Instant::now() < deadline, "the waiter never waited");
            std::thread::sleep(Duration::from_millis(1));
        }

        drop(first);
        let again = lock_repo_for_commit(&git_dir).unwrap();
        order_tx.send("returning").unwrap();
        drop(again);
        waiter.join().unwrap();

        let order: Vec<&str> = order_rx.try_iter().collect();
        assert_eq!(order, ["waiter", "returning"]);
    }
}
