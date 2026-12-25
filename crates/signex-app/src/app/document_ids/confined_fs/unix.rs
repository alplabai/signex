//! Unix (Linux and macOS): the folder is opened, then walked up through
//! `..` handles until the project folder's device and inode (inside) or the
//! top of the tree (outside); the file is opened relative to the folder
//! handle with `O_NOFOLLOW | O_NONBLOCK`, so a link swapped in at its name
//! is refused and a FIFO cannot hang the open.
//!
//! FROZEN (decided 2026-12-17, Hakan): never widened in place; retired by
//! moving its callers behind ports. See `docs/architecture/confine-freeze.md`.

use std::ffi::{CStr, CString, OsStr};
use std::fs::File;
use std::io::{self, Write as _};
use std::os::fd::AsRawFd as _;
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::{MetadataExt as _, OpenOptionsExt as _, PermissionsExt as _};
use std::path::Path;

use crate::app::handle_fs::openat;

use super::{Root, TEMP_ATTEMPTS, a_link, temp_name};

/// A folder's device and inode.
pub(super) type Identity = (u64, u64);

/// Deepest a folder may sit under the project folder before the walk up
/// gives up (and refuses).
const MAX_DEPTH: usize = 4096;

pub(super) fn identity(folder: &Path) -> io::Result<Identity> {
    let meta = std::fs::metadata(folder)?;
    Ok((meta.dev(), meta.ino()))
}

/// An opened folder that was found inside the project.
pub(super) struct Folder {
    handle: File,
}

/// Open `folder` (links on the way followed) and refuse it unless the
/// folder opened lies inside `root`.
pub(super) fn open_folder(root: &Root, folder: &Path) -> io::Result<Folder> {
    let handle = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(folder)?;
    if !walks_up_to(&handle, root.id)? {
        return Err(super::outside(folder));
    }
    Ok(Folder { handle })
}

/// Whether `folder`, walking up through `..`, reaches `root`.
fn walks_up_to(folder: &File, root: Identity) -> io::Result<bool> {
    let mut current = folder.try_clone()?;
    for _ in 0..MAX_DEPTH {
        let here = current.metadata()?;
        let here = (here.dev(), here.ino());
        if here == root {
            return Ok(true);
        }
        let parent = openat(
            &current,
            c"..",
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC,
            0,
        )?;
        let up = parent.metadata()?;
        // The top of the tree is its own parent.
        if (up.dev(), up.ino()) == here {
            return Ok(false);
        }
        current = parent;
    }
    Ok(false)
}

/// Open `name` in `folder` to read, never through a link.
pub(super) fn open_file(folder: &Folder, name: &OsStr) -> io::Result<File> {
    let c = c_name(name)?;
    let flags = libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC;
    openat(&folder.handle, &c, flags, 0).map_err(|e| link_refused(e, name))
}

/// Write `bytes` to `name` in `folder` through a temporary file renamed
/// over it; with `new`, only where nothing is.
pub(super) fn write(folder: &Folder, name: &OsStr, bytes: &[u8], new: bool) -> io::Result<()> {
    let target = c_name(name)?;
    let existing = stat_at(folder, &target)?;
    let mut permissions = None;
    if let Some(stat) = existing {
        if new {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        let kind = stat.st_mode & libc::S_IFMT;
        if kind == libc::S_IFLNK {
            return Err(a_link(name));
        }
        if kind != libc::S_IFREG {
            return Err(io::Error::other(format!(
                "{} is not a regular file; it was not replaced",
                Path::new(name).display()
            )));
        }
        if stat.st_mode & 0o222 == 0 {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!(
                    "{} is read-only; it was not replaced",
                    Path::new(name).display()
                ),
            ));
        }
        #[allow(
            clippy::useless_conversion,
            reason = "mode_t is u32 on Linux and u16 on macOS"
        )]
        let mode = u32::from(stat.st_mode & 0o7777);
        permissions = Some(std::fs::Permissions::from_mode(mode));
    }
    if new {
        // The claim: the name is taken now, or the write fails here.
        let claim = libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW;
        drop(openat(
            &folder.handle,
            &target,
            claim | libc::O_CLOEXEC,
            0o666,
        )?);
    }
    let landed = write_temp_and_rename(folder, name, &target, bytes, permissions);
    if landed.is_err() && new {
        unlink_at(folder, &target);
    }
    landed?;
    // The rename itself made durable; best effort, the bytes are synced.
    if let Err(error) = folder.handle.sync_all() {
        tracing::warn!(%error, "could not sync the folder of a confined write");
    }
    Ok(())
}

fn write_temp_and_rename(
    folder: &Folder,
    name: &OsStr,
    target: &CStr,
    bytes: &[u8],
    permissions: Option<std::fs::Permissions>,
) -> io::Result<()> {
    let (mut file, temp) = create_temp(folder, name)?;
    let written = file
        .write_all(bytes)
        .and_then(|()| match permissions {
            Some(permissions) => file.set_permissions(permissions),
            None => Ok(()),
        })
        .and_then(|()| file.sync_all());
    drop(file);
    let landed = written.and_then(|()| rename_at(folder, &temp, target));
    if landed.is_err() {
        unlink_at(folder, &temp);
    }
    landed
}

fn create_temp(folder: &Folder, name: &OsStr) -> io::Result<(File, CString)> {
    let flags = libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC;
    for _ in 0..TEMP_ATTEMPTS {
        let temp = c_name(&temp_name(name))?;
        match openat(&folder.handle, &temp, flags, 0o666) {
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

fn c_name(name: &OsStr) -> io::Result<CString> {
    CString::new(name.as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "a NUL in a name"))
}

/// `ELOOP` from an `O_NOFOLLOW` open: a link at the name.
fn link_refused(error: io::Error, name: &OsStr) -> io::Error {
    if error.raw_os_error() == Some(libc::ELOOP) {
        a_link(name)
    } else {
        error
    }
}

/// What is at `name` in `folder`, the link itself if it is one; `None`
/// when nothing is.
fn stat_at(folder: &Folder, name: &CStr) -> io::Result<Option<libc::stat>> {
    // SAFETY: a zeroed `stat` is a valid out-parameter.
    let mut stat: libc::stat = unsafe { std::mem::zeroed() };
    // SAFETY: the folder handle is open, `name` is a valid C string and
    // `stat` is writable.
    let found = unsafe {
        libc::fstatat(
            folder.handle.as_raw_fd(),
            name.as_ptr(),
            &raw mut stat,
            libc::AT_SYMLINK_NOFOLLOW,
        )
    };
    if found == 0 {
        return Ok(Some(stat));
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() == Some(libc::ENOENT) {
        Ok(None)
    } else {
        Err(error)
    }
}

fn rename_at(folder: &Folder, from: &CStr, to: &CStr) -> io::Result<()> {
    let fd = folder.handle.as_raw_fd();
    // SAFETY: the folder handle is open and both names are valid C strings.
    let done = unsafe { libc::renameat(fd, from.as_ptr(), fd, to.as_ptr()) };
    if done == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Remove `name` from `folder`; a failure leaves a stray file only.
fn unlink_at(folder: &Folder, name: &CStr) {
    // SAFETY: the folder handle is open and `name` is a valid C string.
    let done = unsafe { libc::unlinkat(folder.handle.as_raw_fd(), name.as_ptr(), 0) };
    if done != 0 {
        tracing::warn!(
            error = %io::Error::last_os_error(),
            "could not remove a temporary file of a confined write"
        );
    }
}
