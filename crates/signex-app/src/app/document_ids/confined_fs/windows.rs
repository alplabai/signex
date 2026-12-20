//! Windows: Windows has no `openat`. The folder is opened and held without
//! `FILE_SHARE_DELETE`, so it cannot be renamed or replaced (by a junction,
//! say) while it is held, and its final path, as the system resolves the
//! opened handle, must lie inside the project folder. The file is opened
//! with `FILE_FLAG_OPEN_REPARSE_POINT` (a link is opened as itself and
//! refused) and its own final path must lie in the held folder; a write's
//! temporary file is checked the same way before anything is written to
//! it. The same approach, and the same handle calls (`app::handle_fs`), as
//! the agent journals (`agent/journal/safe_fs.rs`).
//!
//! FROZEN (decided 2026-12-17, Hakan): never widened in place; retired by
//! moving its callers behind ports. See `docs/architecture/confine-freeze.md`.

use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io::{self, Write as _};
use std::os::windows::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};

use crate::app::handle_fs::reparse_is_a_link;
use crate::app::handle_fs::windows::{
    BACKUP_SEMANTICS, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_REPARSE_POINT, attribute_tag, final_path, information,
};

use super::{Root, TEMP_ATTEMPTS, a_link, temp_name};

/// An opened folder that was found inside the project, held while it is
/// used.
pub(super) struct Folder {
    path: PathBuf,
    /// The folder's final path as the system resolved the held handle.
    resolved: PathBuf,
    _held: File,
}

/// Open and hold `folder` (links on the way followed) and refuse it unless
/// the folder opened lies inside `root`.
pub(super) fn open_folder(root: &Root, folder: &Path) -> io::Result<Folder> {
    let held = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(BACKUP_SEMANTICS)
        .open(folder)?;
    if information(&held)?.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
        return Err(super::outside(folder));
    }
    let resolved = final_path(&held)?;
    if !resolved.starts_with(&root.path) {
        return Err(super::outside(folder));
    }
    Ok(Folder {
        path: folder.to_path_buf(),
        resolved,
        _held: held,
    })
}

/// Open `name` in `folder` to read, never through a link. Only a name
/// surrogate (a symbolic link, a junction) is a link: another reparse point
/// (a cloud-file placeholder, a deduplicated file) is opened again without
/// `FILE_FLAG_OPEN_REPARSE_POINT`, so the system serves its bytes, and the
/// final-path check on that second handle decides.
pub(super) fn open_file(folder: &Folder, name: &OsStr) -> io::Result<File> {
    let path = folder.path.join(name);
    let itself = OpenOptions::new()
        .read(true)
        .custom_flags(OPEN_REPARSE_POINT)
        .open(&path)?;
    let (attributes, tag) = attribute_tag(&itself)?;
    if attributes & FILE_ATTRIBUTE_DIRECTORY != 0 || reparse_is_a_link(attributes, tag) {
        return Err(a_link(name));
    }
    let file = if attributes & FILE_ATTRIBUTE_REPARSE_POINT == 0 {
        itself
    } else {
        drop(itself);
        let served = OpenOptions::new().read(true).open(&path)?;
        if information(&served)?.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
            return Err(a_link(name));
        }
        served
    };
    require_in(folder, &file, name)?;
    Ok(file)
}

/// Write `bytes` to `name` in `folder` through a temporary file renamed
/// over it; with `new`, only where nothing is.
pub(super) fn write(folder: &Folder, name: &OsStr, bytes: &[u8], new: bool) -> io::Result<()> {
    let target = folder.path.join(name);
    match std::fs::symlink_metadata(&target) {
        Ok(_) if new => return Err(io::Error::from(io::ErrorKind::AlreadyExists)),
        Ok(meta) if meta.file_type().is_symlink() => return Err(a_link(name)),
        Ok(meta) if !meta.is_file() => {
            return Err(io::Error::other(format!(
                "{} is not a regular file; it was not replaced",
                target.display()
            )));
        }
        Ok(meta) if meta.permissions().readonly() => {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("{} is read-only; it was not replaced", target.display()),
            ));
        }
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    if new {
        // The claim: the name is taken now, or the write fails here.
        let claim = OpenOptions::new()
            .write(true)
            .create_new(true)
            .custom_flags(OPEN_REPARSE_POINT)
            .open(&target)?;
        let inside = require_in(folder, &claim, name);
        drop(claim);
        if let Err(error) = inside {
            remove(&target);
            return Err(error);
        }
    }
    let landed = write_temp_and_rename(folder, name, &target, bytes);
    if landed.is_err() && new {
        remove(&target);
    }
    landed
}

fn write_temp_and_rename(
    folder: &Folder,
    name: &OsStr,
    target: &Path,
    bytes: &[u8],
) -> io::Result<()> {
    let (mut file, temp) = create_temp(folder, name)?;
    // Before anything is written to it: it must lie in the held folder.
    let written = require_in(folder, &file, name)
        .and_then(|()| file.write_all(bytes))
        .and_then(|()| file.sync_all());
    drop(file);
    let landed = written.and_then(|()| std::fs::rename(&temp, target));
    if landed.is_err() {
        remove(&temp);
    }
    landed
}

fn create_temp(folder: &Folder, name: &OsStr) -> io::Result<(File, PathBuf)> {
    for _ in 0..TEMP_ATTEMPTS {
        let temp = folder.path.join(temp_name(name));
        let opened = OpenOptions::new()
            .write(true)
            .create_new(true)
            .custom_flags(OPEN_REPARSE_POINT)
            .open(&temp);
        match opened {
            Ok(file) => return Ok((file, temp)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free temporary file name",
    ))
}

/// Refuse `file` unless the system resolves it to a path in `folder` as it
/// was resolved when the folder was opened.
fn require_in(folder: &Folder, file: &File, name: &OsStr) -> io::Result<()> {
    let resolved = final_path(file)?;
    if resolved.starts_with(&folder.resolved) {
        Ok(())
    } else {
        Err(a_link(name))
    }
}

/// Remove `path`; a failure leaves a stray file only.
fn remove(path: &Path) {
    if let Err(error) = std::fs::remove_file(path) {
        tracing::warn!(%error, "could not remove a temporary file of a confined write");
    }
}
