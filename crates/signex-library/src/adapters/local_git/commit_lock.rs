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
//! "Fairness"), so one that commits in a loop cannot starve another (#3671).

use std::fs::File;
use std::path::Path;

use super::write_lock::{WRITE_LOCK_WAIT, Waited, open_lock_file, queue_path, wait_for};

/// Held while one commit is made; released on drop.
#[must_use = "the lock is released as soon as this is dropped"]
pub(super) struct CommitLock {
    _file: File,
}

/// Take the commit lock of the repository whose git directory is `git_dir`,
/// waiting up to [`WRITE_LOCK_WAIT`]. `Ok(None)` on a filesystem that cannot
/// lock: the commit goes ahead unserialised across processes, as it did
/// before. `Err` is the reason a lock still held past the wait refuses the
/// commit; the save it follows is already on disk.
pub(super) fn lock_repo_for_commit(git_dir: &Path) -> Result<Option<CommitLock>, String> {
    let path = git_dir.join("signex").join("commit.lock");
    let Ok(file) = open_lock_file(&path) else {
        return Ok(None);
    };
    // Queue first, and let the queue go once the lock is ours, so the
    // committer behind us is the next to take it.
    let queue = match open_lock_file(&queue_path(&path)) {
        Ok(queue) => match wait_for(&queue) {
            Waited::Locked => Some(queue),
            Waited::TimedOut => return Err(held_too_long(&path)),
            Waited::Unsupported(_) => None,
        },
        Err(_) => None,
    };
    match wait_for(&file) {
        Waited::Locked => {
            drop(queue);
            Ok(Some(CommitLock { _file: file }))
        }
        Waited::TimedOut => Err(held_too_long(&path)),
        Waited::Unsupported(_) => Ok(None),
    }
}

fn held_too_long(lock: &Path) -> String {
    format!(
        "another Signex process is committing to this repository (lock {} held for over {} s)",
        lock.display(),
        WRITE_LOCK_WAIT.as_secs()
    )
}

#[cfg(test)]
mod tests {
    use std::fs::TryLockError;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use super::*;

    /// #3671: a committer that releases the lock and at once asks for it
    /// again takes it only after the committer already waiting for it.
    /// Without the queue it won nearly every time: its release and re-take
    /// leave no gap for a waiter that polls.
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
            std::thread::spawn(move || {
                let lock = lock_repo_for_commit(&git_dir).unwrap();
                order_tx.send("waiter").unwrap();
                drop(lock);
            })
        };
        wait_until_queued(&git_dir.join("signex").join("commit.lock"));

        drop(first);
        let again = lock_repo_for_commit(&git_dir).unwrap();
        order_tx.send("returning").unwrap();
        drop(again);
        waiter.join().unwrap();

        let order: Vec<&str> = order_rx.try_iter().collect();
        assert_eq!(order, ["waiter", "returning"]);
    }

    /// Return once another thread holds the queue of the lock at `lock`.
    fn wait_until_queued(lock: &Path) {
        let queue = open_lock_file(&queue_path(lock)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match queue.try_lock() {
                Err(TryLockError::WouldBlock) => return,
                Ok(()) => queue.unlock().unwrap(),
                Err(TryLockError::Error(e)) => panic!("cannot probe the queue: {e}"),
            }
            assert!(Instant::now() < deadline, "the waiter never queued");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}
