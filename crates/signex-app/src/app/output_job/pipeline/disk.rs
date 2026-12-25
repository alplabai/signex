//! What the package's disks share: their messages, the owned-folder rule,
//! and the direct file system, [`LocalDisk`]. Only Clear's deletes and its
//! checks (`clear_disk.rs`) and the written-files list (`written.rs`) still
//! use the direct file system: Clear needs the `delete` capability no
//! catalog row holds yet, and the list lives in the person's own data
//! folder, outside every bound root (write-ledger.md, "`ArtifactSink`:
//! scope and timing").

use std::path::{Component, Path, PathBuf};

use signex_i18n::{MessageId, Translatable, ids};
use signex_types::output_job::is_owned_folder;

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
pub(super) fn outside_project(folder: &Path, project: &Path) -> Translatable {
    Translatable::new(ids::OUTPUT_JOB_PACKAGE_OUTSIDE_PROJECT)
        .arg("folder", folder.display().to_string())
        .arg("project", project.display().to_string())
}

/// The direct file system, for Clear alone.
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
        true => Err(Translatable::new(ids::OUTPUT_JOB_PACKAGE_OWNED_FOLDER)
            .arg("folder", folder.display().to_string())),
        false => Ok(()),
    }
}

/// Whether `below`, a place below the project folder, lies in a dot folder
/// or a folder of the project's own content, or names no plain folder.
fn lies_in_owned_folder(below: &Path) -> bool {
    below.components().any(|part| match part {
        Component::Normal(name) => is_owned_folder(&name.to_string_lossy()),
        _ => true,
    })
}
