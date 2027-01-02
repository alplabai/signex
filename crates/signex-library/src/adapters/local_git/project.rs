//! Project-scoped git adapter — local version control for `.snxprj`
//! and its sibling design files (`.snxsch`, `.snxpcb`, `.snxmat`,
//! `.snxnet`, `.snxbom`, `.snxout`).
//!
//! Sister module to [`local_git::LocalGitAdapter`] (which manages the
//! `.snxlib` directory). This adapter operates at *project-root*
//! scope — the parent directory of the `.snxprj` file — so the same
//! repo covers schematic, PCB, simulation models, and exported
//! artefacts.
//!
//! ```text
//! my-project/                          (project_root — git working tree)
//! ├── my-project.snxprj                (manifest)
//! ├── sheets/<name>.snxsch
//! ├── pcb/<name>.snxpcb
//! ├── models/                          (3D models, optionally LFS-tracked)
//! ├── outputs/                         (.snxout, generated)
//! ├── .gitattributes                   (lf for .snx*, binary for .step etc)
//! └── .git/
//! ```
//!
//! Per-file commit semantics: every save dispatches a single
//! `commit_path(rel_path, message)` after the atomic write succeeds.
//! Failure surfaces as a non-modal status-bar warning — the user's
//! data is on disk regardless of whether git captures it.
//!
//! Public surface (mirrors the v0.22 PROJECT_GIT_PLAN.md spec):
//! - [`LocalGitProjectAdapter::open_or_init`]
//! - [`LocalGitProjectAdapter::commit_path`]
//! - [`LocalGitProjectAdapter::commit_external_change`]
//! - [`LocalGitProjectAdapter::file_history`]
//! - [`LocalGitProjectAdapter::restore_at`]
//!
//! Concurrency: per-instance `Mutex` serialises every git operation
//! that mutates `.git/index`. Mirrors the
//! [`local_git::LocalGitAdapter`] HI-11 fix.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::adapter::{HistoryEntry, LibraryError};
use crate::git_identity::identity_for_repo;

/// The most commits [`LocalGitProjectAdapter::last_commit_time_for`] looks
/// back through; a file last touched further back reads as never committed.
pub const LAST_COMMIT_WALK: usize = 2_000;

/// Project-scoped git adapter.
///
/// Construct via [`LocalGitProjectAdapter::open_or_init`]; the
/// adapter does *not* take ownership of the project file itself —
/// the app layer continues to write `.snxprj` / `.snxsch` etc.
/// atomically. The adapter is purely the version-control layer.
#[derive(Debug)]
pub struct LocalGitProjectAdapter {
    project_root: PathBuf,
    /// Serialises concurrent commits to avoid `.git/index.lock` races
    /// when two threads try to commit at the same time. Same fix as
    /// HI-11 on [`local_git::LocalGitAdapter`].
    git_lock: Mutex<()>,
}

impl LocalGitProjectAdapter {
    /// Open the git repo at `project_root`, or `git init` if no
    /// `.git/` directory exists yet. Returns the adapter.
    ///
    /// The initial commit is *not* created here — `commit_path` is
    /// the first commit on a freshly-initialised repo. The migration
    /// flow in the app layer is responsible for the "Initial commit
    /// (Signex import)" call after `git init` when the user first
    /// opts into version control.
    pub fn open_or_init(project_root: PathBuf) -> Result<Self, LibraryError> {
        if !project_root.is_dir() {
            return Err(LibraryError::Backend(format!(
                "project_root is not a directory: {}",
                project_root.display()
            )));
        }
        let dot_git = project_root.join(".git");
        if !dot_git.exists() {
            // A copied project with no `.git` on the Desktop must not turn
            // the Desktop into a repository on the next save (#1205).
            if let Some(reason) =
                crate::vcs_target_guard::system_version_control_refusal(&project_root, None)
            {
                return Err(LibraryError::VersionControlRefused(reason));
            }
            git2::Repository::init(&project_root)
                .map_err(|e| LibraryError::Backend(format!("git init: {e}")))?;
        } else {
            // Probe — fail early if the path exists but isn't a real
            // repo (e.g. a stray file named `.git`).
            git2::Repository::open(&project_root)
                .map_err(|e| LibraryError::Backend(format!("git open: {e}")))?;
        }
        Ok(Self {
            project_root,
            git_lock: Mutex::new(()),
        })
    }

    /// Commit a single file with the supplied message. `rel_path` is
    /// relative to the project root and uses forward slashes.
    /// Returns the commit OID on success, or `None` when the staged tree
    /// matches HEAD's (an unchanged save), in which case no commit is
    /// made (#149).
    ///
    /// Uses an unborn-HEAD-tolerant parent-commit lookup so the very
    /// first commit on a fresh `git init` succeeds without the
    /// caller needing to handle that edge case.
    pub fn commit_path(
        &self,
        rel_path: &Path,
        message: &str,
    ) -> Result<Option<git2::Oid>, LibraryError> {
        self.commit_staged(None, rel_path, None, message)
    }

    /// Like [`Self::commit_path`], but commits exactly `content` as the file
    /// `rel_path` instead of reading the working tree. A save that knows the
    /// bytes it wrote uses this so a later edit to the file (an external
    /// editor, a History restore) cannot change what the commit records. A
    /// `filter=lfs` path stores `content` as an LFS object and commits its
    /// pointer, as [`Self::commit_path`] does for the file.
    pub fn commit_path_with_bytes(
        &self,
        rel_path: &Path,
        content: &[u8],
        message: &str,
    ) -> Result<Option<git2::Oid>, LibraryError> {
        self.commit_staged(None, rel_path, Some(content), message)
    }

    /// Commit `rel_path` and drop `removed_rel_path` from the tree and the
    /// index in the same commit, so a file moved from `removed_rel_path`
    /// to `rel_path` is recorded as a rename and leaves no unstaged
    /// deletion behind. Both paths are project-relative. `None` when the
    /// resulting tree matches HEAD's.
    pub fn commit_rename(
        &self,
        removed_rel_path: &Path,
        rel_path: &Path,
        message: &str,
    ) -> Result<Option<git2::Oid>, LibraryError> {
        self.commit_staged(Some(removed_rel_path), rel_path, None, message)
    }

    fn commit_staged(
        &self,
        removed_rel_path: Option<&Path>,
        rel_path: &Path,
        content: Option<&[u8]>,
        message: &str,
    ) -> Result<Option<git2::Oid>, LibraryError> {
        // v0.23 — reject obviously dangerous `rel_path`. Internal
        // callers strip-prefix from absolute paths so this guards
        // against future callers that forget. Both absolute paths
        // and `..` components could land git2 outside the project
        // root, breaking the repo invariants.
        for path in std::iter::once(rel_path).chain(removed_rel_path) {
            if path.is_absolute()
                || path
                    .components()
                    .any(|c| matches!(c, std::path::Component::ParentDir))
            {
                return Err(LibraryError::Backend(format!(
                    "rel_path must be project-relative without `..`: {}",
                    path.display()
                )));
            }
        }
        // Poison errors are recovered with `into_inner` because the
        // mutex protects only `.git/index.lock` ordering — a panic
        // mid-commit can't corrupt the lock state in a way that
        // matters for the next caller (libgit2's index re-validates
        // on each open).
        let _guard = self.git_lock.lock().unwrap_or_else(|e| e.into_inner());
        let repo = git2::Repository::open(&self.project_root)
            .map_err(|e| LibraryError::Backend(format!("git open: {e}")))?;
        let (sig_name, sig_email) = identity_for_repo(&repo)?;
        let sig = git2::Signature::now(&sig_name, &sig_email)
            .map_err(|e| LibraryError::Backend(format!("git signature: {e}")))?;

        // One commit at a time per repository, across adapters and
        // processes (#893): `git_lock` only covers this instance.
        let _commit_lock = super::commit_lock::lock_repo_for_commit(repo.path()).map_err(|e| {
            LibraryError::Backend(format!("git commit {}: {e}", rel_path.display()))
        })?;

        let final_message = if message.is_empty() {
            format!("save {}", rel_path.display())
        } else {
            message.to_string()
        };
        super::helpers::retry_on_git_lock(repo.path(), || {
            super::helpers::stage_and_commit(
                &repo,
                removed_rel_path.as_slice(),
                rel_path,
                content,
                &sig,
                &final_message,
            )
        })
        .map_err(|e| LibraryError::Backend(format!("git commit {}: {e}", rel_path.display())))
    }

    /// Commit an externally-edited file (user opened the file in a
    /// text editor and saved). Wraps [`commit_path`] with a
    /// reasonable default message when the caller doesn't have
    /// context. `None` means the staged tree matched HEAD's and nothing
    /// was committed.
    pub fn commit_external_change(
        &self,
        abs_path: &Path,
        message: &str,
    ) -> Result<Option<git2::Oid>, LibraryError> {
        let rel = abs_path.strip_prefix(&self.project_root).map_err(|_| {
            LibraryError::Backend(format!(
                "commit_external_change: {} is not under {}",
                abs_path.display(),
                self.project_root.display(),
            ))
        })?;
        let final_message = if message.is_empty() {
            format!("User edit (out of app): {}", rel.display())
        } else {
            message.to_string()
        };
        self.commit_path(rel, &final_message)
    }

    /// When the newest commit that touched `rel_path` was made (`git log -1
    /// -- <path>`, the committer time). `None` when there is no repository,
    /// HEAD is unborn, or the path was not touched in the last
    /// [`LAST_COMMIT_WALK`] commits (it then reads as never committed).
    pub fn last_commit_time_for(
        &self,
        rel_path: &Path,
    ) -> Result<Option<chrono::DateTime<chrono::Utc>>, LibraryError> {
        self.last_commit_time_within(rel_path, LAST_COMMIT_WALK)
    }

    /// [`Self::last_commit_time_for`] with the walk bound given.
    pub fn last_commit_time_within(
        &self,
        rel_path: &Path,
        max_commits: usize,
    ) -> Result<Option<chrono::DateTime<chrono::Utc>>, LibraryError> {
        if !self.project_root.join(".git").exists() {
            return Ok(None);
        }
        let repo = git2::Repository::open(&self.project_root)
            .map_err(|e| LibraryError::Backend(format!("git open: {e}")))?;
        let rel_str = rel_path.to_string_lossy().replace('\\', "/");
        let seconds = crate::git_history::last_touch_seconds(&repo, &rel_str, max_commits)?;
        Ok(seconds.and_then(|seconds| chrono::DateTime::from_timestamp(seconds, 0)))
    }

    /// Per-file commit history newest-first. Returns up to `limit`
    /// entries. Walks the repo's commit graph filtering on commits
    /// whose tree differs from at least one parent at `rel_path`.
    /// Equivalent to `git log -- <rel_path>` semantics.
    ///
    /// Empty when no `.git/` exists, the path has never been
    /// committed, or HEAD is unborn (fresh `git init` before any
    /// commit).
    pub fn file_history(
        &self,
        rel_path: &Path,
        limit: usize,
    ) -> Result<Vec<HistoryEntry>, LibraryError> {
        if !self.project_root.join(".git").exists() {
            return Ok(Vec::new());
        }
        let repo = git2::Repository::open(&self.project_root)
            .map_err(|e| LibraryError::Backend(format!("git open: {e}")))?;
        let Some(walk) = crate::git_history::head_walk(&repo)? else {
            return Ok(Vec::new());
        };

        let rel_str = rel_path.to_string_lossy().replace('\\', "/");
        let mut entries: Vec<HistoryEntry> = Vec::new();
        // v0.23 — DoS guard. `file_history` walks the entire commit
        // graph until `limit` matches, which is bounded for hand-
        // authored project repos but unbounded for forks that rarely
        // touch `rel_path`. Cap at 10× requested limit to avoid
        // pathological hangs; if more matches exist they'll surface
        // on a subsequent call with a higher `limit`.
        let max_visited = limit.saturating_mul(10).max(limit);
        for (visited, oid_res) in walk.enumerate() {
            if entries.len() >= limit || visited >= max_visited {
                break;
            }
            let oid =
                oid_res.map_err(|e| LibraryError::Backend(format!("git revwalk oid: {e}")))?;
            let commit = repo
                .find_commit(oid)
                .map_err(|e| LibraryError::Backend(format!("git find commit: {e}")))?;
            // Diff against the first parent (or empty tree for the
            // root commit). If `rel_path` is touched, include the
            // commit + populate diff stats.
            let stats = commit_diff_stats_for_path(&repo, &commit, &rel_str)?;
            if stats.is_none() {
                continue;
            }
            let stats = stats.unwrap();
            entries.push(history_entry_from_commit(&commit, stats));
        }
        Ok(entries)
    }

    /// The bytes `rel_path` had in `commit_oid`. Writes nothing.
    pub fn version_at(
        &self,
        rel_path: &Path,
        commit_oid: git2::Oid,
    ) -> Result<Vec<u8>, LibraryError> {
        let repo = git2::Repository::open(&self.project_root)
            .map_err(|e| LibraryError::Backend(format!("git open: {e}")))?;
        let commit = repo
            .find_commit(commit_oid)
            .map_err(|e| LibraryError::Backend(format!("git find commit: {e}")))?;
        let tree = commit
            .tree()
            .map_err(|e| LibraryError::Backend(format!("git tree: {e}")))?;
        let entry = tree.get_path(rel_path).map_err(|e| {
            LibraryError::Backend(format!(
                "{} not present at {}: {e}",
                rel_path.display(),
                commit_oid
            ))
        })?;
        let blob = repo
            .find_blob(entry.id())
            .map_err(|e| LibraryError::Backend(format!("git find blob: {e}")))?;
        Ok(blob.content().to_vec())
    }

    /// [`Self::version_at`] for a caller that holds the commit as the hex
    /// string the History panel shows and does not depend on `git2`.
    pub fn version_at_sha(&self, rel_path: &Path, sha: &str) -> Result<Vec<u8>, LibraryError> {
        self.version_at(rel_path, parsed_sha(sha)?)
    }

    /// Write `content` to `rel_path` if `is_known` takes what the file holds
    /// now (`None`: there is no file). Returns whether it was written; a
    /// refused write leaves the file as it is.
    ///
    /// A file inside one of the project's libraries is read, asked about and
    /// written under that library's write lock, so another Signex process
    /// saving into it cannot interleave (#906). Any file is read again right
    /// before the write, and a version `is_known` was not asked about is not
    /// replaced. The write is atomic and goes through a symlink (#1827); a
    /// folder that is gone is refused, not re-created (#1828).
    pub fn replace_if(
        &self,
        rel_path: &Path,
        content: &[u8],
        is_known: &mut dyn FnMut(Option<&[u8]>) -> bool,
    ) -> Result<bool, LibraryError> {
        let abs = self.project_root.join(rel_path);
        let mut rewrite = |held: Option<&[u8]>| -> Result<Option<Vec<u8>>, LibraryError> {
            Ok(is_known(held).then(|| content.to_vec()))
        };
        let library = super::enclosing_library_file(&abs)
            .filter(|library| library.starts_with(&self.project_root));
        match library {
            Some(library) => super::rewrite_file_under_library_lock(&library, &abs, &mut rewrite),
            None => crate::adapter::rewrite_file(&abs, &mut rewrite),
        }
    }

    /// Restore `rel_path` to the state captured by `commit_oid`, whatever the
    /// file holds now, and return the bytes written. A caller that commits
    /// the restore passes them to [`Self::commit_path_with_bytes`], so the
    /// commit records the revision that was restored even if the file is
    /// edited again before it runs. Written as [`Self::replace_if`] writes.
    ///
    /// Does NOT create a new commit: that is the caller's.
    pub fn restore_at(
        &self,
        rel_path: &Path,
        commit_oid: git2::Oid,
    ) -> Result<Vec<u8>, LibraryError> {
        let content = self.version_at(rel_path, commit_oid)?;
        self.replace_if(rel_path, &content, &mut |_| true)?;
        Ok(content)
    }

    /// Project root that this adapter manages.
    pub fn project_root(&self) -> &Path {
        &self.project_root
    }

    /// String-SHA-keyed alternative to [`Self::restore_at`]. Parses the
    /// argument as a hex commit OID, then forwards.
    pub fn restore_at_from_sha(&self, rel_path: &Path, sha: &str) -> Result<Vec<u8>, LibraryError> {
        self.restore_at(rel_path, parsed_sha(sha)?)
    }

    /// Bring the project's `.gitattributes` up to the v0.22 spec as a
    /// Signex-managed block:
    /// - `text eol=lf` for every `.snx*` extension so git stays
    ///   line-ending stable across Windows / macOS / Linux
    ///   collaborators.
    /// - `binary` for `.step` / `.wrl` / `.png` / `.pdf` so git
    ///   doesn't try to diff or merge them.
    /// - When `use_lfs` is on, `filter=lfs` for the 3D model extensions,
    ///   `assets/3d-models/**` and the raster assets (`assets/*.png`, ...).
    ///
    /// An existing file is merged, not replaced: only the lines between the
    /// managed markers change, every other byte is the user's. Duplicate or
    /// unbalanced markers return an error and leave the file untouched.
    ///
    /// The file is staged + committed by the migration flow's
    /// initial-commit step; callers don't need a separate commit.
    pub fn write_gitattributes(&self, use_lfs: bool) -> Result<(), LibraryError> {
        signex_types::project_vcs_files::ensure_gitattributes(&self.project_root, use_lfs)
            .map_err(|e| LibraryError::Backend(format!("write .gitattributes: {e}")))
    }
}

fn parsed_sha(sha: &str) -> Result<git2::Oid, LibraryError> {
    git2::Oid::from_str(sha).map_err(|e| LibraryError::Backend(format!("invalid sha `{sha}`: {e}")))
}

/// Diff-stat summary for one commit's touch on a single file.
/// `additions` / `deletions` are the line counts ; `files_changed`
/// records the path so the History panel can render it.
struct CommitPathStats {
    files_changed: Vec<String>,
    additions: u32,
    deletions: u32,
}

/// Returns `Some(stats)` when `commit` touched `rel_str`; `None` when
/// it didn't. Replaces the v0.22 `commit_touches_path` boolean
/// version — populating stats here avoids a second tree-walk per row.
fn commit_diff_stats_for_path(
    repo: &git2::Repository,
    commit: &git2::Commit<'_>,
    rel_str: &str,
) -> Result<Option<CommitPathStats>, LibraryError> {
    let tree = commit
        .tree()
        .map_err(|e| LibraryError::Backend(format!("git commit tree: {e}")))?;
    if commit.parent_count() == 0 {
        // Root commit — file appears here if the tree contains it.
        // Stats are derived from the file's blob size approximated as
        // newline count (additions only; no parent to diff against).
        let entry = match tree.get_path(Path::new(rel_str)) {
            Ok(e) => e,
            Err(_) => return Ok(None),
        };
        let blob = repo
            .find_blob(entry.id())
            .map_err(|e| LibraryError::Backend(format!("git find blob: {e}")))?;
        let additions = blob.content().iter().filter(|&&b| b == b'\n').count() as u32;
        return Ok(Some(CommitPathStats {
            files_changed: vec![rel_str.to_string()],
            additions,
            deletions: 0,
        }));
    }
    let parent = commit
        .parent(0)
        .map_err(|e| LibraryError::Backend(format!("git commit parent: {e}")))?;
    let parent_tree = parent
        .tree()
        .map_err(|e| LibraryError::Backend(format!("git parent tree: {e}")))?;
    let mut opts = git2::DiffOptions::new();
    opts.pathspec(rel_str)
        .map_err(|e| LibraryError::Backend(format!("git diff path: {e}")))?;
    let diff = repo
        .diff_tree_to_tree(Some(&parent_tree), Some(&tree), Some(&mut opts))
        .map_err(|e| LibraryError::Backend(format!("git diff: {e}")))?;
    if diff.deltas().count() == 0 {
        return Ok(None);
    }
    let stats = diff
        .stats()
        .map_err(|e| LibraryError::Backend(format!("git diff stats: {e}")))?;
    Ok(Some(CommitPathStats {
        files_changed: vec![rel_str.to_string()],
        additions: stats.insertions() as u32,
        deletions: stats.deletions() as u32,
    }))
}

fn history_entry_from_commit(commit: &git2::Commit<'_>, stats: CommitPathStats) -> HistoryEntry {
    HistoryEntry {
        files_changed: stats.files_changed,
        additions: stats.additions,
        deletions: stats.deletions,
        ..HistoryEntry::from_commit(commit)
    }
}
