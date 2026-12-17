//! Working-tree files hashed once for a commit, before `index.lock` is
//! taken (#3757): the sweep of pending files and a commit's extra files.

use std::path::{Path, PathBuf};

use crate::adapters::local_git::lfs;

/// A working-tree file ready to commit.
pub(crate) struct PreparedFile {
    pub path: PathBuf,
    /// The blob the commit records: the clean-filtered bytes, or the LFS
    /// pointer for a `filter=lfs` path.
    pub blob: git2::Oid,
    /// The index entry `git add` makes for the file, its stat taken with the
    /// bytes that were hashed and its id set to `blob`. `None` when the
    /// repository's index could not be opened; the index update then stages
    /// the file itself.
    pub entry: Option<git2::IndexEntry>,
}

/// One result per file, so one unreadable file does not hold back the rest;
/// the outer error is the repository failing as a whole.
pub(crate) type Prepared = Result<Vec<Result<PreparedFile, git2::Error>>, git2::Error>;

/// Reads and hashes the working-tree files a commit records.
pub(crate) trait WorkingFiles {
    /// Each of `rel_paths` hashed and its blob stored, once.
    fn prepare(&self, repo: &git2::Repository, rel_paths: &[&Path]) -> Prepared;

    /// [`Self::prepare`] where any file failing fails the lot.
    fn prepare_all(
        &self,
        repo: &git2::Repository,
        rel_paths: &[&Path],
    ) -> Result<Vec<PreparedFile>, git2::Error> {
        self.prepare(repo, rel_paths)?.into_iter().collect()
    }
}

/// The files read from the working tree, through the repository's own index
/// so its clean filters, case and file-mode settings apply.
pub(crate) struct LocalWorkingFiles;

impl WorkingFiles for LocalWorkingFiles {
    fn prepare(&self, repo: &git2::Repository, rel_paths: &[&Path]) -> Prepared {
        let workdir = repo
            .workdir()
            .ok_or_else(|| git2::Error::from_str("repository has no working tree"))?;
        let Ok(mut index) = repo.index() else {
            return Ok(rel_paths
                .iter()
                .map(|path| without_entry(repo, workdir, path))
                .collect());
        };
        let prepared = rel_paths
            .iter()
            .map(|path| with_entry(repo, &mut index, workdir, path))
            .collect();
        // `repo.index()` is shared: drop the in-memory additions again.
        index.read(true)?;
        Ok(prepared)
    }
}

fn with_entry(
    repo: &git2::Repository,
    index: &mut git2::Index,
    workdir: &Path,
    rel_path: &Path,
) -> Result<PreparedFile, git2::Error> {
    note_hashed(rel_path);
    index.add_path(rel_path)?;
    let mut entry = index
        .get_path(rel_path, 0)
        .ok_or_else(|| git2::Error::from_str("staged entry missing"))?;
    if lfs::is_lfs_path(repo, rel_path)? {
        // The entry holds the raw bytes; the commit records the pointer.
        entry.id = lfs::blob_for_path(repo, workdir, rel_path)?;
    }
    Ok(PreparedFile {
        path: rel_path.to_path_buf(),
        blob: entry.id,
        entry: Some(entry),
    })
}

fn without_entry(
    repo: &git2::Repository,
    workdir: &Path,
    rel_path: &Path,
) -> Result<PreparedFile, git2::Error> {
    Ok(PreparedFile {
        path: rel_path.to_path_buf(),
        blob: lfs::blob_for_path(repo, workdir, rel_path)?,
        entry: None,
    })
}

/// Note, in tests, that the working file at `rel_path` was read and hashed.
#[cfg(test)]
pub(crate) fn note_hashed(rel_path: &Path) {
    HASHED.with(|paths| paths.borrow_mut().push(rel_path.to_path_buf()));
}

#[cfg(not(test))]
pub(crate) fn note_hashed(_: &Path) {}

#[cfg(test)]
thread_local! {
    static HASHED: std::cell::RefCell<Vec<PathBuf>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The working files this thread hashed since the last call (tests only).
#[cfg(test)]
pub(crate) fn take_hashed() -> Vec<PathBuf> {
    HASHED.with(|paths| std::mem::take(&mut *paths.borrow_mut()))
}
