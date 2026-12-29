//! One export file written by its path: a command's outside every open
//! project, or a picked file whose volume keeps no stable identity
//! (write-ledger.md, "A command's export", "A picked file"). Reached only
//! through `ArtifactSink::write_file_by_path`.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use signex_io::{
    ArtifactWrite, EffectScope, Failure, FileByPathOutcome, FileByPathWrite, FileNotWritten,
    StoreKey,
};
use signex_io_platform_fs::{Landing, Root};
use signex_types::atomic_io::{atomic_write, atomic_write_new};

use crate::artifact_sink::{artifact_failure, land};
use crate::folder_by_path::{io_failure, lies_within};
use crate::picked_folder::folder_failure;
use crate::scoped_fs::path_of;

/// Land `write`, whose place `scope` must reach.
pub(crate) fn write_now(scope: &EffectScope, asked: &FileByPathWrite) -> FileByPathOutcome {
    let write = &asked.file;
    let failed = FileNotWritten::Failed;
    let path = path_of(&write.key).ok_or(failed(Failure::UnsupportedKey))?;
    let folder = path.parent().ok_or(failed(Failure::UnsupportedKey))?;
    let roots = scope.confine().write();
    if names_place(roots, &write.key) {
        match asked.replaces_link && path.is_symlink() {
            true => refuse_non_file_behind(&path)?,
            false => refuse_taken(&path, write.replace)?,
        }
        return land_by_path(&path, folder, write);
    }
    let root = roots
        .iter()
        .filter_map(path_of)
        .find(|root| lies_within(root, &path))
        .ok_or(failed(Failure::RefusedReference))?;
    refuse_taken(&path, write.replace)?;
    land_within(&root, &path, folder, write)
}

/// Whether `roots` name the file at `key` itself, or the folder it is in.
fn names_place(roots: &BTreeSet<StoreKey>, key: &StoreKey) -> bool {
    let depth = key.names().len();
    roots
        .iter()
        .any(|root| key.starts_with(root) && depth <= root.names().len() + 1)
}

/// Refuse a link at `path`, anything there that is not a file, and without
/// `replace` a file.
fn refuse_taken(path: &Path, replace: bool) -> FileByPathOutcome {
    match std::fs::symlink_metadata(path) {
        Ok(there) if there.file_type().is_symlink() => {
            Err(FileNotWritten::Failed(Failure::LinkAtName))
        }
        Ok(there) if !there.is_file() => Err(FileNotWritten::NotAFile),
        Ok(_) if !replace => Err(FileNotWritten::AlreadyThere),
        // What cannot be looked at is for the write to say.
        Ok(_) | Err(_) => Ok(()),
    }
}

/// Refuse the link at `path` when it leads to a folder or a device. One that
/// leads to a file or to nothing is the write's to replace: its rename takes
/// the link's name and never follows it.
fn refuse_non_file_behind(path: &Path) -> FileByPathOutcome {
    match std::fs::metadata(path) {
        Ok(behind) if !behind.is_file() => Err(FileNotWritten::NotAFile),
        Ok(_) | Err(_) => Ok(()),
    }
}

fn land_by_path(path: &Path, folder: &Path, write: &ArtifactWrite) -> FileByPathOutcome {
    std::fs::create_dir_all(folder)
        .map_err(|error| FileNotWritten::FolderNotMade(io_failure(&error)))?;
    let landed = match write.replace {
        true => atomic_write(path, &write.bytes),
        false => atomic_write_new(path, &write.bytes),
    };
    landed.map_err(|error| match error.kind() {
        // Another program put it there since the look above.
        io::ErrorKind::AlreadyExists if !write.replace => FileNotWritten::AlreadyThere,
        _ => FileNotWritten::Failed(io_failure(&error)),
    })
}

/// Land `write` through the folder `root`, held for this write, so a folder
/// swapped for a link after the look is not written through (#3443).
fn land_within(
    root: &Path,
    path: &Path,
    folder: &Path,
    write: &ArtifactWrite,
) -> FileByPathOutcome {
    let failed = FileNotWritten::Failed;
    let name = path.file_name().ok_or(failed(Failure::UnsupportedKey))?;
    let folder = settled(folder).ok_or(failed(Failure::RefusedReference))?;
    let held = Root::open(root).map_err(|error| failed(folder_failure(error)))?;
    held.create_folders(&folder)
        .map_err(|error| FileNotWritten::FolderNotMade(artifact_failure(error)))?;
    land(&held, &folder.join(name), write, Landing::Replace).map_err(failed)
}

/// `folder` with the part of it that is there resolved, links and `..`
/// included, and the names still to be made as given.
fn settled(folder: &Path) -> Option<PathBuf> {
    folder.ancestors().find_map(|part| {
        let real = std::fs::canonicalize(part).ok()?;
        Some(real.join(folder.strip_prefix(part).ok()?))
    })
}
