//! A save whose file write succeeded is a successful save, even when the git
//! commit after it fails (#858).
//!
//! The failed commit is reported as [`CommitOutcome::NotCommitted`], never an
//! error: the bytes are on disk, so rolling the save back or refusing it
//! would lose work for a problem the user did not cause. Every commit path of
//! the adapter goes through [`LocalGitAdapter::commit_change_with`], which
//! keeps a ledger of the files whose commit failed. The next commit, of any
//! file of the library, records the whole ledger with it; an explicit
//! [`LocalGitAdapter::commit_pending`] does the same on its own.
//!
//! A failed commit changes nothing but the ledger. The commit is built from
//! HEAD's tree and the on-disk index is touched only after it succeeded (see
//! `helpers::stage_and_commit_with`), so there is nothing to restore after a
//! failure, and HEAD moved by another process or adapter in between cannot
//! make a later commit record a revert.

use std::collections::{BTreeSet, HashSet};

use super::helpers::*;
use super::*;
use crate::adapter::{HeldBackFile, UncommittedChanges};
use crate::io_ports::{LocalWorkingFiles, WorkingFiles};

/// Files saved but not committed, and what was already reported about them.
#[derive(Debug, Default)]
pub(super) struct UncommittedLedger {
    /// Library-relative paths, forward slashes. A path that no longer
    /// exists is committed as a removal.
    paths: BTreeSet<String>,
    /// Why the latest attempt failed.
    reason: Option<String>,
    /// Failure causes already warned about this session: one warning per
    /// cause, not one per save.
    reported: HashSet<String>,
    /// Pending files commits left out since the app last asked (#1729).
    held_back: Vec<HeldBackFile>,
}

/// One commit attempt that landed.
struct Landed {
    oid: Option<git2::Oid>,
    /// Ledger files it could not read; they stay pending.
    held: Vec<HeldBackFile>,
}

/// The ledger files a commit records besides the caller's own.
#[derive(Default)]
struct Sweep {
    /// Each pending file with its hash, taken once for the whole commit.
    extras: Vec<(String, PreparedFile)>,
    removed: Vec<String>,
    held: Vec<HeldBackFile>,
}

impl Sweep {
    fn names(&self) -> Vec<String> {
        self.extras
            .iter()
            .map(|(name, _)| name)
            .chain(&self.removed)
            .cloned()
            .collect()
    }
}

impl LocalGitAdapter {
    fn ledger(&self) -> std::sync::MutexGuard<'_, UncommittedLedger> {
        self.uncommitted.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// [`LibraryAdapter::uncommitted_changes`].
    pub(super) fn pending_changes(&self) -> Option<UncommittedChanges> {
        let ledger = self.ledger();
        if ledger.paths.is_empty() {
            return None;
        }
        Some(UncommittedChanges {
            paths: ledger.paths.iter().cloned().collect(),
            reason: ledger.reason.clone().unwrap_or_default(),
        })
    }

    /// [`LibraryAdapter::commit_pending`]: commit the ledger on its own. A
    /// ledger whose files are all gone is a commit of removals only.
    pub(super) fn commit_pending_changes(&self, message: &str) -> CommitOutcome {
        let n = self.ledger().paths.len();
        if n == 0 {
            return CommitOutcome::NothingToCommit;
        }
        let fallback = format!("commit {n} saved change(s)");
        self.commit_paths(None, None, &[], message, &fallback)
    }

    /// Stage `rel_path` (and `extra_rel_paths`, dropping `removed_rel_path`)
    /// and commit, together with every file the ledger still holds. A
    /// failure is the returned outcome, never an `Err`: the caller's write
    /// is already on disk.
    pub(super) fn commit_change_with(
        &self,
        removed_rel_path: Option<&str>,
        rel_path: &str,
        extra_rel_paths: &[String],
        message: &str,
        fallback_message: &str,
    ) -> CommitOutcome {
        self.commit_paths(
            removed_rel_path,
            Some(rel_path),
            extra_rel_paths,
            message,
            fallback_message,
        )
    }

    /// [`Self::commit_change_with`] where the main file is optional: `None`
    /// commits only the extras, the ledger and removals.
    fn commit_paths(
        &self,
        removed_rel_path: Option<&str>,
        rel_path: Option<&str>,
        extra_rel_paths: &[String],
        message: &str,
        fallback_message: &str,
    ) -> CommitOutcome {
        if !self.root_dir.join(".git").exists() {
            return CommitOutcome::NothingToCommit;
        }
        // HI-11: serialise concurrent commits in this process. Two
        // threads each opening their own `git2::Repository` and
        // calling `index().add_path()` race on `.git/index.lock`; the
        // loser would surface as a `git add: error` failure to the
        // user despite no real conflict.
        let _git_guard = self.git_lock.lock().unwrap_or_else(|e| e.into_inner());
        let removed: Vec<String> = removed_rel_path.map(str::to_owned).into_iter().collect();
        let message = if message.is_empty() {
            fallback_message
        } else {
            message
        };
        // The managed ignore block rides with this commit; on a failure it
        // joins the ledger like the caller's files.
        let riders: Vec<String> = self.merge_ignore_rules_for_commit().into_iter().collect();
        let mut extras: Vec<String> = extra_rel_paths.to_vec();
        extras.extend(riders.iter().cloned());
        let message = with_riders(message, &riders);
        match self.try_commit(&removed, rel_path, &extras, &message) {
            Ok(landed) => {
                self.settle_ledger(landed.held);
                match landed.oid {
                    Some(_) => CommitOutcome::Committed,
                    None => CommitOutcome::NothingToCommit,
                }
            }
            Err(reason) => self.note_not_committed(&removed, rel_path, &extras, reason),
        }
    }

    /// [`LibraryAdapter::take_held_back_files`].
    pub(super) fn take_held_back(&self) -> Vec<HeldBackFile> {
        std::mem::take(&mut self.ledger().held_back)
    }

    /// Record `reason` as reported; `true` the first time.
    pub(super) fn note_reported(&self, reason: &str) -> bool {
        self.ledger().reported.insert(reason.to_owned())
    }

    /// Seed the ledger from the working tree: library-owned files that
    /// differ from HEAD (a save whose commit failed in an earlier session, an
    /// outside edit) are listed as uncommitted, so the banner and the next
    /// commit know about them after a restart. Best effort; a repository
    /// that cannot be read lists nothing.
    pub(super) fn seed_uncommitted_from_working_tree(&self) {
        if !self.root_dir.join(".git").exists() {
            return;
        }
        let found = match self.working_tree_changes() {
            Ok(found) => found,
            Err(e) => {
                tracing::debug!(
                    target: "signex::library",
                    "could not look for uncommitted library files: {e}"
                );
                return;
            }
        };
        if found.is_empty() {
            return;
        }
        let mut ledger = self.ledger();
        ledger.paths.extend(found);
        ledger.reason.get_or_insert_with(|| {
            "library files differ from the last commit (found when the library was opened)"
                .to_owned()
        });
    }

    /// Library-relative paths of library-owned files that differ between
    /// HEAD and the working tree, including untracked and deleted ones.
    fn working_tree_changes(&self) -> Result<BTreeSet<String>, git2::Error> {
        let repo = git2::Repository::open(&self.root_dir)?;
        super::ignore_rules::apply_managed_rules(&repo)?;
        let head_tree = match repo.head() {
            Ok(head) => Some(head.peel_to_tree()?),
            Err(e) if e.code() == git2::ErrorCode::UnbornBranch => None,
            Err(e) => return Err(e),
        };
        let mut opts = git2::DiffOptions::new();
        // A read: leave `.git/index` and its lock alone (libgit2 2.0
        // refreshes stale entries by default).
        opts.include_untracked(true)
            .recurse_untracked_dirs(true)
            .include_typechange(true)
            .update_index(false);
        if let Some(name) = self.file_path.file_name().and_then(|n| n.to_str()) {
            opts.pathspec(name)?;
        }
        for dir in [
            SYMBOLS_DIR,
            FOOTPRINTS_DIR,
            SIMS_DIR,
            crate::datasheet_asset::DATASHEET_ASSET_DIR,
            crate::picture_asset::PICTURE_ASSET_DIR,
        ] {
            opts.pathspec(dir)?;
        }
        let diff = repo.diff_tree_to_workdir_with_index(head_tree.as_ref(), Some(&mut opts))?;
        Ok(diff
            .deltas()
            .filter_map(|delta| {
                let file = if delta.status() == git2::Delta::Deleted {
                    delta.old_file()
                } else {
                    delta.new_file()
                };
                file.path().map(|p| p.to_string_lossy().replace('\\', "/"))
            })
            .collect())
    }

    /// The library moved to another directory: the ledger named files of the
    /// old repository, so it is dropped and the new directory is looked at.
    pub(super) fn reset_uncommitted_for_new_root(&self) {
        *self.ledger() = UncommittedLedger::default();
        self.seed_uncommitted_from_working_tree();
    }

    /// A commit landed: only the files it held back stay pending, and each
    /// is queued for the app to report.
    fn settle_ledger(&self, held: Vec<HeldBackFile>) {
        let mut ledger = self.ledger();
        ledger.paths = held.iter().map(|file| file.path.clone()).collect();
        ledger.reason = held
            .first()
            .map(|file| format!("could not read {}: {}", file.path, file.reason));
        ledger.held_back.extend(held);
    }

    /// One attempt, under the in-process git lock. `Err` is the reason.
    fn try_commit(
        &self,
        removed: &[String],
        rel_path: Option<&str>,
        extra_rel_paths: &[String],
        message: &str,
    ) -> Result<Landed, String> {
        let repo = git2::Repository::open(&self.root_dir).map_err(|e| format!("git open: {e}"))?;
        let (sig_name, sig_email) = identity_for_repo(&repo).map_err(|e| e.to_string())?;
        let sig = git2::Signature::now(&sig_name, &sig_email)
            .map_err(|e| format!("git signature: {e}"))?;
        let _commit_lock = super::commit_lock::lock_repo_for_commit(repo.path())?;

        let own = Own {
            removed,
            rel_path,
            extras: extra_rel_paths,
        };
        let sweep = self
            .plan_sweep(&repo, &own)
            .map_err(|e| e.message().to_owned())?;
        let swept = sweep.names();
        // History stays truthful: the commit says what else it holds.
        let message = if swept.is_empty() {
            message.to_owned()
        } else {
            format!("{message}\n\nalso commits pending: {}", swept.join(", "))
        };
        let oid = own
            .commit(&repo, &sig, &message, &sweep)
            .map_err(|e| e.message().to_owned())?;
        Ok(Landed {
            oid,
            held: sweep.held,
        })
    }

    /// The ledger files to record with this commit. Files an earlier failed
    /// commit left behind ride along; a file that is gone is committed as a
    /// removal, so a rename whose commit failed is recorded whole. Clutter
    /// the managed ignore block names is dropped from the ledger (only when
    /// HEAD does not track it); a file the commit could not hash (unreadable,
    /// a directory, an LFS read error) is held back and stays pending.
    fn plan_sweep(&self, repo: &git2::Repository, own: &Own<'_>) -> Result<Sweep, git2::Error> {
        let files: &dyn WorkingFiles = &LocalWorkingFiles;
        let head = match repo.head() {
            Ok(head) => Some(head.peel_to_tree()?),
            Err(e) if e.code() == git2::ErrorCode::UnbornBranch => None,
            Err(e) => return Err(e),
        };
        let tracked = |rel: &str| {
            head.as_ref()
                .is_some_and(|t| t.get_path(Path::new(rel)).is_ok())
        };
        let mut sweep = Sweep::default();
        let mut present: Vec<String> = Vec::new();
        for pending in self.ledger().paths.iter() {
            if own.holds(pending)
                || (super::ignore_rules::is_managed_clutter(pending) && !tracked(pending))
            {
                continue;
            }
            if self.root_dir.join(pending).symlink_metadata().is_err() {
                sweep.removed.push(pending.clone());
                continue;
            }
            present.push(pending.clone());
        }
        let paths: Vec<&Path> = present.iter().map(Path::new).collect();
        let prepared = files.prepare(repo, &paths)?;
        for (pending, hashed) in present.into_iter().zip(prepared) {
            match hashed {
                Ok(file) => sweep.extras.push((pending, file)),
                Err(e) => sweep.held.push(HeldBackFile {
                    path: pending,
                    reason: e.message().to_owned(),
                }),
            }
        }
        Ok(sweep)
    }

    /// Remember the files of a failed commit and, once per cause, say so.
    fn note_not_committed(
        &self,
        removed: &[String],
        rel_path: Option<&str>,
        extra_rel_paths: &[String],
        reason: String,
    ) -> CommitOutcome {
        let first_time = {
            let mut ledger = self.ledger();
            ledger.paths.extend(rel_path.map(str::to_owned));
            ledger.paths.extend(extra_rel_paths.iter().cloned());
            ledger.paths.extend(removed.iter().cloned());
            ledger.reason = Some(reason.clone());
            ledger.reported.insert(reason.clone())
        };
        let library = self
            .file_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if first_time {
            tracing::warn!(
                target: "signex::library",
                "Saved, not committed: {reason} (library {library}; the next commit of the library includes it)"
            );
        } else {
            tracing::debug!(
                target: "signex::library",
                "saved, still not committed ({library}): {reason}"
            );
        }
        CommitOutcome::NotCommitted { reason }
    }
}

/// The caller's own part of a commit.
struct Own<'a> {
    removed: &'a [String],
    rel_path: Option<&'a str>,
    extras: &'a [String],
}

/// `message` naming the files that ride along unasked (the merged ignore
/// block), so history says what the commit holds.
fn with_riders(message: &str, riders: &[String]) -> String {
    if riders.is_empty() {
        return message.to_owned();
    }
    format!("{message}\n\nalso commits: {}", riders.join(", "))
}

impl Own<'_> {
    fn holds(&self, path: &str) -> bool {
        Some(path) == self.rel_path
            || self.extras.iter().any(|p| p == path)
            || self.removed.iter().any(|p| p == path)
    }

    /// Commit the caller's paths plus `sweep`'s.
    fn commit(
        &self,
        repo: &git2::Repository,
        sig: &git2::Signature<'_>,
        message: &str,
        sweep: &Sweep,
    ) -> Result<Option<git2::Oid>, git2::Error> {
        let removed: Vec<&Path> = self
            .removed
            .iter()
            .chain(&sweep.removed)
            .map(Path::new)
            .collect();
        let files: &dyn WorkingFiles = &LocalWorkingFiles;
        let own_extras: Vec<&Path> = self.extras.iter().map(Path::new).collect();
        let own_extras = files.prepare_all(repo, &own_extras)?;
        let extras: Vec<&PreparedFile> = own_extras
            .iter()
            .chain(sweep.extras.iter().map(|(_, file)| file))
            .collect();
        retry_on_git_lock(repo.path(), || {
            stage_and_commit_with(
                repo,
                &removed,
                self.rel_path.map(Path::new),
                None,
                &extras,
                sig,
                message,
            )
        })
    }
}

/// Safety net (#1729): an adapter dropped with held-back files nobody asked
/// for still names them. The app drains every adapter it commits through
/// (`signex-app` `library::held_back`), so this stays quiet in practice.
impl Drop for LocalGitAdapter {
    fn drop(&mut self) {
        let held = std::mem::take(&mut self.ledger().held_back);
        for file in held {
            tracing::warn!(
                target: "signex::library",
                "Not committed, kept pending: could not read {} ({}) in {}",
                file.path,
                file.reason,
                self.root_dir.display()
            );
        }
    }
}
