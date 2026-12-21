//! The disk a package is written through (IO grant series S3). A person's
//! run writes through the `ArtifactSink` (`sink_disk.rs`); the runs nobody
//! is there to ask (on save, keep up to date, before close, the CLI and an
//! agent) have no ports installed and keep the direct file system here,
//! [`LocalDisk`], until their shells install the sink. Clear's deletes and
//! its checks, and the written-files list, stay on the direct file system
//! for every run: Clear needs the `delete` capability no catalog row holds
//! yet, and the list lives in the person's own data folder, outside every
//! bound root (write-ledger.md, "`ArtifactSink`: scope and timing").

use std::path::{Component, Path, PathBuf};

use signex_i18n::{MessageId, Translatable, ids};
use signex_types::output_job::{is_owned_folder, release_candidates};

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

/// `path` is a folder where a file goes.
pub(super) fn is_a_folder(path: &Path) -> Translatable {
    Translatable::new(ids::OUTPUT_JOB_PACKAGE_IS_A_FOLDER).arg("path", path.display().to_string())
}

/// `folder` is not inside the project folder `project`.
/// `LocalDisk::confined` builds the same message inline; change both.
pub(super) fn outside_project(folder: &Path, project: &Path) -> Translatable {
    Translatable::new(ids::OUTPUT_JOB_PACKAGE_OUTSIDE_PROJECT)
        .arg("folder", folder.display().to_string())
        .arg("project", project.display().to_string())
}

/// What package asks of the disk. Each answer is the one the direct file
/// system gives, so the checks above it decide the same way on both paths.
pub(super) trait PackageDisk {
    /// `Err` unless `folder`, links followed, lies below the real project
    /// folder `project` and in no folder of its own content
    /// ([`is_owned_folder`]).
    fn refuse_owned_folder(&self, folder: &Path, project: &Path) -> Result<(), Translatable>;

    /// `Err` unless `folder`, links followed, is inside `project`.
    fn confined(&self, folder: &Path, project: &Path) -> Result<(), Translatable>;

    /// The first release folder for `name` in `base` where nothing is.
    fn first_free(&self, base: &Path, name: &str) -> Option<PathBuf>;

    /// The real place of what is at `path`, links followed; `None` when
    /// nothing is there (a link counts as something).
    fn real_name(&self, path: &Path) -> Result<Option<PathBuf>, Translatable>;

    /// `Err` naming `path` when a folder is at it, links followed, where a
    /// file goes.
    fn refuse_folder(&self, path: &Path) -> Result<(), Translatable>;

    /// Make `folder` and the missing folders above it.
    fn make_folders(&self, folder: &Path) -> Result<(), Translatable>;

    /// Write `file`'s bytes at `path` crash-safely, replacing a file there.
    fn write(&self, path: &Path, file: &JobFile) -> Result<(), Translatable>;
}

/// The direct file system: the old path, for the runs that have no ports.
pub(super) struct LocalDisk;

/// `path`, links followed ([`resolved`]), below the real project folder;
/// `None` when it is not inside it.
pub(super) fn real_below(path: &Path, project: &Path) -> Option<PathBuf> {
    let at = resolved(path)?;
    let root = std::fs::canonicalize(project).ok()?;
    at.strip_prefix(&root).ok().map(Path::to_path_buf)
}

/// `Err` naming `folder` when it lies in a folder of the project's own
/// content; `None` for `below` is a folder not below the project at all.
pub(super) fn owned_folder_refusal(
    folder: &Path,
    below: Option<PathBuf>,
) -> Result<(), Translatable> {
    match below.is_none_or(|below| lies_in_owned_folder(&below)) {
        true => Err(owned_folder(folder)),
        false => Ok(()),
    }
}

/// Whether `below`, a place below the project folder, lies in a dot folder
/// or a folder of the project's own content, or names no plain folder.
/// `LocalDisk::refuse_owned_folder` holds the same rule inline; change both.
fn lies_in_owned_folder(below: &Path) -> bool {
    below.components().any(|part| match part {
        Component::Normal(name) => is_owned_folder(&name.to_string_lossy()),
        _ => true,
    })
}

fn owned_folder(folder: &Path) -> Translatable {
    Translatable::new(ids::OUTPUT_JOB_PACKAGE_OWNED_FOLDER)
        .arg("folder", folder.display().to_string())
}

impl PackageDisk for LocalDisk {
    // `owned_folder_refusal` on the direct file system, kept as the line it
    // moved from so the IO census pairs it (scripts/check_io_census.sh);
    // change both (parity: sink_disk_tests.rs).
    fn refuse_owned_folder(&self, folder: &Path, project: &Path) -> Result<(), Translatable> {
        let in_owned_folder = real_below(folder, project).is_none_or(|below| {
            below.components().any(|part| match part {
                Component::Normal(name) => is_owned_folder(&name.to_string_lossy()),
                _ => true,
            })
        });
        match in_owned_folder {
            true => Err(owned_folder(folder)),
            false => Ok(()),
        }
    }

    // The message is `outside_project`'s, inline as the census pairs it.
    fn confined(&self, folder: &Path, project: &Path) -> Result<(), Translatable> {
        crate::app::output_job::write::confined(folder, project).map_err(|_| {
            Translatable::new(ids::OUTPUT_JOB_PACKAGE_OUTSIDE_PROJECT)
                .arg("folder", folder.display().to_string())
                .arg("project", project.display().to_string())
        })
    }

    fn first_free(&self, base: &Path, name: &str) -> Option<PathBuf> {
        release_candidates(name)
            .map(|candidate| base.join(candidate))
            .find(|candidate| !candidate.exists())
    }

    fn real_name(&self, path: &Path) -> Result<Option<PathBuf>, Translatable> {
        if std::fs::symlink_metadata(path).is_err() {
            return Ok(None);
        }
        let real = std::fs::canonicalize(path).map_err(|e| read_failed(path, &e))?;
        Ok(Some(real))
    }

    fn refuse_folder(&self, path: &Path) -> Result<(), Translatable> {
        if path.is_dir() {
            return Err(is_a_folder(path));
        }
        Ok(())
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
