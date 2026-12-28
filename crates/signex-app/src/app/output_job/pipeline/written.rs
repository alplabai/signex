//! The files earlier runs of a job wrote (#3275): Clear the folder deletes
//! only these. The list lives in the person's own data folder, one file per
//! job named after the job file's real path, never in the project, so a
//! cloned project cannot name files for Clear to delete. Blocking: read and
//! written by Package, off the UI thread. Rules: docs/OUTPUT_JOBS.md,
//! "Package".

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};
use signex_i18n::{Translatable, ids};

/// The folder of the lists inside the data folder.
const LISTS_FOLDER: &str = "output-job-written";

/// The folder the lists live in: the person's own data folder; a test build
/// or a headless run under a config-root override uses that config folder,
/// so it never reads or changes the person's own lists. `None`: no data
/// folder, so no list is read or kept and Clear deletes nothing.
pub(crate) fn lists_dir() -> Option<PathBuf> {
    if crate::config_root::is_test_redirect_active() || crate::config_root::is_override_active() {
        return crate::config_root::config_root().map(|dir| dir.join(LISTS_FOLDER));
    }
    dirs::data_local_dir().map(|dir| dir.join("signex").join(LISTS_FOLDER))
}

/// The list of the job file at `job` in `dir`: 32 hex characters of the
/// SHA-256 of its real path, so the name is stable and holds no path text.
/// `None` when the job file has no real path.
fn list_file(dir: &Path, job: &Path) -> Option<PathBuf> {
    let canonical = std::fs::canonicalize(job).ok()?;
    let digest = Sha256::digest(canonical.to_string_lossy().as_bytes());
    let hex: String = digest.iter().take(16).map(|b| format!("{b:02x}")).collect();
    Some(dir.join(format!("{hex}.txt")))
}

/// The real path of `path`, when it has one and fits on one line of a list.
fn real_line(path: &Path) -> Option<PathBuf> {
    let real = std::fs::canonicalize(path).ok()?;
    let text = real.to_str()?;
    (!text.contains(['\n', '\r'])).then_some(real)
}

/// The files earlier runs of one job wrote, by real path.
#[derive(Clone)]
pub(super) struct WrittenList {
    /// Where the list is kept; `None` keeps nothing.
    file: Option<PathBuf>,
    paths: BTreeSet<PathBuf>,
}

impl WrittenList {
    /// The list of `job` in `dir`. No list yet is an empty one; a list that
    /// cannot be read is empty too, and the error is the second value, so
    /// Clear deletes nothing that run and the person is told.
    pub(super) fn read(dir: Option<&Path>, job: &Path) -> (Self, Option<Translatable>) {
        let file = dir.and_then(|dir| list_file(dir, job));
        let mut list = Self {
            file,
            paths: BTreeSet::new(),
        };
        let Some(path) = &list.file else {
            return (list, None);
        };
        match std::fs::read_to_string(path) {
            Ok(text) => {
                list.paths = text
                    .lines()
                    .filter(|l| !l.is_empty())
                    .map(PathBuf::from)
                    .collect();
                (list, None)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (list, None),
            Err(e) => {
                let why = Translatable::new(ids::OUTPUT_JOB_PACKAGE_WRITTEN_LIST_UNREAD)
                    .arg("path", path.display().to_string())
                    .arg("error", e.to_string());
                (list, Some(why))
            }
        }
    }

    /// The listed files below `folder`, links followed, by their names below
    /// it, `/`-separated; none when it is not there yet.
    pub(super) fn names_below(&self, folder: &Path) -> BTreeSet<String> {
        let Ok(real) = std::fs::canonicalize(folder) else {
            return BTreeSet::new();
        };
        self.paths
            .iter()
            .filter_map(|path| path.strip_prefix(&real).ok())
            .map(|below| {
                let names: Vec<_> = below.iter().map(|name| name.to_string_lossy()).collect();
                names.join("/")
            })
            .collect()
    }

    /// The list without its records below `cleared`, the real place of the
    /// folder Clear runs in: kept before Clear deletes, so no stop leaves a
    /// record of a deleted file or of one already gone for a later Clear to
    /// act on (Hakan 2026-12-20). `None` keeps every record.
    pub(super) fn without_below(&self, cleared: Option<&Path>) -> Self {
        let paths = self.paths.iter();
        Self {
            file: self.file.clone(),
            paths: paths
                .filter(|path| cleared.is_none_or(|at| !path.starts_with(at)))
                .cloned()
                .collect(),
        }
    }

    /// Keep the list: the files of it still on disk and the files at
    /// `written`, which this run wrote. A file no longer on disk is dropped.
    pub(super) fn save(self, written: &[PathBuf]) -> Result<(), Translatable> {
        let Some(file) = self.file else {
            return Ok(());
        };
        let mut kept: BTreeSet<PathBuf> = self
            .paths
            .into_iter()
            .filter(|path| std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file()))
            .collect();
        kept.extend(written.iter().filter_map(|path| real_line(path)));
        let text: String = kept
            .iter()
            .filter_map(|path| path.to_str())
            .map(|path| format!("{path}\n"))
            .collect();
        let failed = |e: &dyn std::fmt::Display| {
            Translatable::new(ids::OUTPUT_JOB_PACKAGE_WRITTEN_LIST_UNSAVED)
                .arg("path", file.display().to_string())
                .arg("error", e.to_string())
        };
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).map_err(|e| failed(&e))?;
        }
        signex_types::atomic_io::atomic_write(&file, text.as_bytes()).map_err(|e| failed(&e))
    }
}

#[cfg(test)]
#[path = "written_tests.rs"]
mod tests;
