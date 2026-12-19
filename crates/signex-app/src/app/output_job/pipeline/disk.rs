//! The disk a package is written through (IO grant series S3). A person's
//! run writes through the `ArtifactSink` (`sink_disk.rs`); the runs nobody
//! is there to ask (on save, keep up to date, before close, the CLI and an
//! agent) have no ports installed and keep the direct file system here,
//! [`LocalDisk`], until their shells install the sink. Clear's deletes and
//! its checks, and the written-files list, stay on the direct file system
//! for every run: Clear needs the `delete` capability no catalog row holds
//! yet, and the list lives in the person's own data folder, outside every
//! bound root (write-ledger.md, "`ArtifactSink`: scope and timing").

use std::path::{Path, PathBuf};

use signex_i18n::{MessageId, Translatable, ids};

use crate::app::handlers::menu::export::job_outputs::JobFile;
use crate::app::output_job::write::resolved;

/// An IO step on `path` failed; `error` is the OS's line.
pub(super) fn io_failed(id: MessageId, path: &Path, error: &dyn std::fmt::Display) -> Translatable {
    Translatable::new(id)
        .arg("path", path.display().to_string())
        .arg("error", error.to_string())
}

/// `path` could not be read; `error` is the OS's line.
pub(super) fn read_failed(path: &Path, error: &dyn std::fmt::Display) -> Translatable {
    io_failed(ids::OUTPUT_JOB_PACKAGE_READ_FAILED, path, error)
}

/// `folder` is not inside the project folder `project`.
pub(super) fn outside_project(folder: &Path, project: &Path) -> Translatable {
    Translatable::new(ids::OUTPUT_JOB_PACKAGE_OUTSIDE_PROJECT)
        .arg("folder", folder.display().to_string())
        .arg("project", project.display().to_string())
}

/// What package asks of the disk. Each answer is the one the direct file
/// system gives, so the checks above it decide the same way on both paths.
pub(super) trait PackageDisk {
    /// `path`, links followed, below the real project folder; `None` when
    /// it is not inside it.
    fn real_below(&self, path: &Path, project: &Path) -> Option<PathBuf>;

    /// `Err` unless `folder`, links followed, is inside `project`.
    fn confined(&self, folder: &Path, project: &Path) -> Result<(), Translatable>;

    /// The first of `candidates` where nothing is.
    fn free(&self, candidates: Vec<PathBuf>) -> Option<PathBuf>;

    /// The real place of what is at `path`, links followed; `None` when
    /// nothing is there (a link counts as something).
    fn real_name(&self, path: &Path) -> Result<Option<PathBuf>, Translatable>;

    /// Whether a folder is at `path`, links followed.
    fn is_dir(&self, path: &Path) -> bool;

    /// Make `folder` and the missing folders above it.
    fn make_folders(&self, folder: &Path) -> Result<(), Translatable>;

    /// Write `file`'s bytes at `path` crash-safely, replacing a file there.
    fn write(&self, path: &Path, file: &JobFile) -> Result<(), Translatable>;
}

/// The direct file system: the old path, for the runs that have no ports.
pub(super) struct LocalDisk;

impl PackageDisk for LocalDisk {
    fn real_below(&self, path: &Path, project: &Path) -> Option<PathBuf> {
        let at = resolved(path)?;
        let root = std::fs::canonicalize(project).ok()?;
        at.strip_prefix(&root).ok().map(Path::to_path_buf)
    }

    fn confined(&self, folder: &Path, project: &Path) -> Result<(), Translatable> {
        crate::app::output_job::write::confined(folder, project)
            .map_err(|_| outside_project(folder, project))
    }

    fn free(&self, candidates: Vec<PathBuf>) -> Option<PathBuf> {
        candidates.into_iter().find(|candidate| !candidate.exists())
    }

    fn real_name(&self, path: &Path) -> Result<Option<PathBuf>, Translatable> {
        if std::fs::symlink_metadata(path).is_err() {
            return Ok(None);
        }
        let real = std::fs::canonicalize(path).map_err(|e| read_failed(path, &e))?;
        Ok(Some(real))
    }

    fn is_dir(&self, path: &Path) -> bool {
        path.is_dir()
    }

    fn make_folders(&self, folder: &Path) -> Result<(), Translatable> {
        let folder = folder.to_path_buf();
        std::fs::create_dir_all(&folder)
            .map_err(|e| io_failed(ids::OUTPUT_JOB_PACKAGE_FOLDER_FAILED, &folder, &e))?;
        Ok(())
    }

    fn write(&self, path: &Path, file: &JobFile) -> Result<(), Translatable> {
        let path = path.to_path_buf();
        signex_types::atomic_io::atomic_write(&path, &file.bytes)
            .map_err(|e| io_failed(ids::OUTPUT_JOB_PACKAGE_WRITE_FAILED, &path, &e))?;
        Ok(())
    }
}
