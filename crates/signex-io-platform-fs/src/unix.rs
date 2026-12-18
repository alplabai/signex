//! Unix (Linux and macOS): the folder is opened, then walked up through `..`
//! handles until the held root's device and inode (inside) or the top of the
//! tree (outside); the file is opened relative to the folder handle with
//! `O_NOFOLLOW | O_NONBLOCK`, so a link swapped in at its name is refused and
//! a FIFO cannot hang the open. Right before a write lands, the folder handle
//! must still be the folder at the checked path, inside the root: a folder
//! moved before that check gives `MissingParentDir` and nothing lands in it.
//! This narrows the moved-folder race, it does not close it: a move between
//! the check and the rename still lands the file in the moved folder
//! (write-ledger.md, B6: a stated limit).
//!
//! A write's temporary file is created readable by its owner only (`0o600`)
//! and gets its final mode (the replaced file's, or the mode a plain create
//! in that folder gives) only once all its bytes are in it.

use std::ffi::{CStr, CString, OsStr};
use std::fs::File;
use std::io::{self, Write as _};
use std::os::fd::AsRawFd as _;
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::{MetadataExt as _, OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};

use crate::handle::openat;
use crate::root::{
    Entry, Parent, Root, TEMP_ATTEMPTS, Unwritten, WriteWarning, Written, before_land,
    permission_copy_fault, temp_created, temp_name,
};
use crate::{ConfineError, RenameLanding};

/// A folder's device and inode.
pub(crate) type Identity = (u64, u64);

/// Deepest a folder may sit under the root before the walk up gives up (and
/// refuses).
const MAX_DEPTH: usize = 4096;

/// The mode a temporary file is created with: its owner only.
const PRIVATE: libc::c_uint = 0o600;

/// The `linkat` errors that mean the file system makes no hard link here
/// (FAT and some network shares: `EPERM`, `ENOTSUP`/`EOPNOTSUPP`, `ENOSYS`;
/// `EXDEV` for a mount that refuses links); only these fall back to the
/// claim. Any other error, `EEXIST` among them, fails the write.
const NO_HARD_LINKS: [libc::c_int; 5] = [
    libc::EPERM,
    libc::ENOTSUP,
    libc::EOPNOTSUPP,
    libc::ENOSYS,
    libc::EXDEV,
];

/// The device and inode of an opened folder bound as a root. On macOS the
/// volume must say its object ids persist (`macos_volume`), or the root is
/// refused (`NoStableIdentity`). Linux has no such capability query to
/// trust, so a root there binds without one (unverified;
/// docs/architecture/confine-freeze.md, "Platform support").
pub(crate) fn identity(handle: &File) -> Result<Identity, ConfineError> {
    #[cfg(target_os = "macos")]
    crate::macos_volume::require_persistent_ids(handle)?;
    let meta = handle.metadata().map_err(ConfineError::from_io)?;
    Ok((meta.dev(), meta.ino()))
}

/// The held folder `folder`, found at `path`, as a root of its own: the
/// handle is kept, as [`Root::open`] keeps it.
pub(crate) fn into_root(folder: Folder, path: PathBuf) -> Result<Root, ConfineError> {
    let id = identity(&folder.handle)?;
    Ok(Root {
        path,
        handle: folder.handle,
        id,
    })
}

/// Make the folder `name` in `folder` (found at `path`; kept when it is
/// there) and open it, never through a link: a link at the name is refused.
/// As a write does, it first checks the held folder is still at `path`,
/// inside the root.
pub(crate) fn create_folder(
    root: &Root,
    folder: &Folder,
    path: &Path,
    name: &OsStr,
) -> Result<Folder, ConfineError> {
    let c = c_name(name)?;
    still_in_place(root, folder, path)?;
    // SAFETY: the folder handle is open and `c` is a valid C string.
    let made = unsafe { libc::mkdirat(folder.handle.as_raw_fd(), c.as_ptr(), 0o777) };
    if made != 0 {
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::AlreadyExists {
            return Err(ConfineError::from_io(error));
        }
    }
    let flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
    match openat(&folder.handle, &c, flags, 0) {
        Ok(handle) => Ok(Folder { handle }),
        // Linux answers `ELOOP` for a link, macOS `ENOTDIR`: ask what is there.
        Err(error) if matches!(error.raw_os_error(), Some(libc::ELOOP | libc::ENOTDIR)) => {
            match entry(folder, name)? {
                Entry::Link => Err(ConfineError::Link),
                _ => Err(ConfineError::NotAFile),
            }
        }
        Err(error) => Err(ConfineError::from_io(error)),
    }
}

/// Append `bytes` to `name` in `folder` (found at `path`), created `0o600`
/// when missing, never through a link, and sync them; the held folder is
/// first checked to be still at `path`, inside the root.
pub(crate) fn append(
    root: &Root,
    folder: &Folder,
    path: &Path,
    name: &OsStr,
    bytes: &[u8],
) -> Result<(), ConfineError> {
    still_in_place(root, folder, path)?;
    let flags = libc::O_WRONLY
        | libc::O_APPEND
        | libc::O_CREAT
        | libc::O_NOFOLLOW
        | libc::O_NONBLOCK
        | libc::O_CLOEXEC;
    let mut file = openat(&folder.handle, &c_name(name)?, flags, PRIVATE).map_err(link_refused)?;
    let meta = file.metadata().map_err(ConfineError::from_io)?;
    if !meta.is_file() {
        return Err(ConfineError::NotAFile);
    }
    // A second name can be a hard link to a file kept outside the root.
    if meta.nlink() != 1 {
        return Err(ConfineError::Link);
    }
    file.write_all(bytes)
        .and_then(|()| file.sync_data())
        .map_err(ConfineError::from_io)
}

/// Rename `from`'s name to `to`'s, relative to their held folders, once both
/// are checked to be still at their paths inside the root, and make the new
/// name durable (best effort: a failed sync is a note).
pub(crate) fn rename(
    root: &Root,
    from: &Parent<'_>,
    to: &Parent<'_>,
    landing: RenameLanding,
) -> Result<Written, ConfineError> {
    let (old, new) = (c_name(from.name)?, c_name(to.name)?);
    still_in_place(root, &from.held, &from.folder)?;
    still_in_place(root, &to.held, &to.folder)?;
    let (from_fd, to_fd) = (from.held.handle.as_raw_fd(), to.held.handle.as_raw_fd());
    match landing {
        RenameLanding::Replace => {
            // SAFETY: both folder handles are open and both names are valid
            // C strings.
            let done = unsafe { libc::renameat(from_fd, old.as_ptr(), to_fd, new.as_ptr()) };
            if done != 0 {
                return Err(ConfineError::from_io(io::Error::last_os_error()));
            }
        }
        RenameLanding::NoReplace => rename_no_replace(from_fd, &old, to_fd, &new)?,
    }
    let mut written = Written::default();
    for folder in [&to.held, &from.held] {
        if let Err(error) = folder.handle.sync_all() {
            written.notes.push(error);
        }
    }
    Ok(written)
}

/// The errors that mean the file system cannot rename without replacing.
const NO_RENAME_EXCL: [libc::c_int; 4] =
    [libc::EINVAL, libc::ENOSYS, libc::ENOTSUP, libc::EOPNOTSUPP];

/// The rename that never replaces: `EEXIST` is `AlreadyExists`, and a file
/// system that cannot do it is `NoReplaceUnsupported`.
fn rename_no_replace(
    from_fd: libc::c_int,
    old: &CStr,
    to_fd: libc::c_int,
    new: &CStr,
) -> Result<(), ConfineError> {
    match renameat_excl(from_fd, old, to_fd, new) {
        None => Err(ConfineError::NoReplaceUnsupported),
        Some(0) => Ok(()),
        Some(_) => {
            let error = io::Error::last_os_error();
            if error
                .raw_os_error()
                .is_some_and(|code| NO_RENAME_EXCL.contains(&code))
            {
                Err(ConfineError::NoReplaceUnsupported)
            } else {
                Err(ConfineError::from_io(error))
            }
        }
    }
}

/// The platform's exclusive rename relative to two folder handles, its
/// return value; `None` where the platform has none.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[allow(
    clippy::unnecessary_wraps,
    reason = "one signature with the twin of a platform that has none"
)]
fn renameat_excl(
    from_fd: libc::c_int,
    old: &CStr,
    to_fd: libc::c_int,
    new: &CStr,
) -> Option<libc::c_int> {
    // SAFETY: both folder handles are open and both names are valid C
    // strings.
    Some(unsafe {
        libc::renameat2(
            from_fd,
            old.as_ptr(),
            to_fd,
            new.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    })
}

#[cfg(target_os = "macos")]
#[allow(
    clippy::unnecessary_wraps,
    reason = "one signature with the twin of a platform that has none"
)]
fn renameat_excl(
    from_fd: libc::c_int,
    old: &CStr,
    to_fd: libc::c_int,
    new: &CStr,
) -> Option<libc::c_int> {
    // SAFETY: both folder handles are open and both names are valid C
    // strings.
    Some(unsafe {
        libc::renameatx_np(
            from_fd,
            old.as_ptr(),
            to_fd,
            new.as_ptr(),
            libc::RENAME_EXCL,
        )
    })
}

#[cfg(not(any(all(target_os = "linux", target_env = "gnu"), target_os = "macos")))]
fn renameat_excl(_: libc::c_int, _: &CStr, _: libc::c_int, _: &CStr) -> Option<libc::c_int> {
    None
}

/// Open the root folder at `path` (already resolved), never through a link.
pub(crate) fn open_root(path: &Path) -> Result<File, ConfineError> {
    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)
        .map_err(|error| {
            // A file where a folder is asked for, as on Windows.
            if error.raw_os_error() == Some(libc::ENOTDIR) {
                ConfineError::NotAFile
            } else {
                link_refused(error)
            }
        })
}

/// Refuse the root unless the held folder is still the folder at its path:
/// gone from there is `MissingParentDir`, anything else there (another
/// folder, a link, which is not followed) is `Outside`.
pub(crate) fn root_in_place(root: &Root) -> Result<(), ConfineError> {
    match std::fs::symlink_metadata(&root.path) {
        Ok(meta) if meta.is_dir() && (meta.dev(), meta.ino()) == root.id => Ok(()),
        Ok(_) => Err(ConfineError::Outside),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            Err(ConfineError::MissingParentDir)
        }
        Err(error) => Err(ConfineError::from_io(error)),
    }
}

/// An opened folder that was found inside the root.
pub(crate) struct Folder {
    handle: File,
}

/// Open `folder` (links on the way followed) and refuse it unless the folder
/// opened lies inside `root`.
pub(crate) fn open_folder(root: &Root, folder: &Path) -> Result<Folder, ConfineError> {
    let handle = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(folder)
        .map_err(ConfineError::from_io)?;
    if !walks_up_to(&handle, root.id).map_err(ConfineError::from_io)? {
        return Err(ConfineError::Outside);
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
pub(crate) fn open_file(folder: &Folder, name: &OsStr) -> Result<File, ConfineError> {
    let c = c_name(name)?;
    let flags = libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC;
    openat(&folder.handle, &c, flags, 0).map_err(link_refused)
}

/// What is at `name` in `folder`, the link itself if it is one.
pub(crate) fn entry(folder: &Folder, name: &OsStr) -> Result<Entry, ConfineError> {
    let Some(stat) = stat_at(folder, &c_name(name)?).map_err(ConfineError::from_io)? else {
        return Ok(Entry::Nothing);
    };
    Ok(match stat.st_mode & libc::S_IFMT {
        libc::S_IFLNK => Entry::Link,
        libc::S_IFREG => Entry::File {
            read_only: stat.st_mode & 0o222 == 0,
        },
        _ => Entry::Other,
    })
}

/// Write `bytes` to `name` in `folder` (found at `path`) through a temporary
/// file: renamed over the name, or with `new` linked in without replacing.
pub(crate) fn write(
    root: &Root,
    folder: &Folder,
    path: &Path,
    name: &OsStr,
    bytes: &[u8],
    new: bool,
) -> Result<Written, Unwritten> {
    let target = c_name(name)?;
    let mut notes = Vec::new();
    let mut warnings = Vec::new();
    #[allow(
        clippy::useless_conversion,
        reason = "mode_t is u32 on Linux and u16 on macOS"
    )]
    let mode = match stat_at(folder, &target).map_err(ConfineError::from_io)? {
        // Permission bits only: setuid, setgid and sticky are never carried
        // onto bytes this write made.
        Some(stat) => Some(FinalMode::Kept(u32::from(stat.st_mode & 0o777))),
        None => match default_mode(folder, name, &mut notes) {
            Ok(mode) => Some(FinalMode::Default(mode)),
            Err(cause) => {
                warnings.push(WriteWarning::LeftPrivate(cause));
                None
            }
        },
    };
    let temp = write_temp(folder, name, bytes, mode, &mut notes, &mut warnings)?;
    let landed = still_in_place(root, folder, path).and_then(|()| {
        if new {
            link_new(folder, temp.name(), &target, &mut notes)
        } else {
            rename_at(folder, temp.name(), &target).map_err(ConfineError::from_io)
        }
    });
    // A replace renamed the temporary file away. A new name is a second link
    // to it, and a failed write leaves it: either way it goes.
    if landed.is_ok() && !new {
        temp.landed();
    } else if let Err(error) = temp.remove() {
        notes.push(error);
    }
    if let Err(cause) = landed {
        return Err(Unwritten { cause, notes });
    }
    // The new name made durable; best effort, the bytes are synced.
    if let Err(error) = folder.handle.sync_all() {
        notes.push(error);
    }
    Ok(Written { notes, warnings })
}

/// The mode a temporary file gets once its bytes are in.
#[derive(Clone, Copy)]
enum FinalMode {
    /// The replaced file's mode: given, or the replace is refused.
    Kept(u32),
    /// What a plain create in the folder gives: given, or the new file stays
    /// owner-only with a warning.
    Default(u32),
}

/// Give the temporary file its final mode (decided 2026-12-17, Hakan). The
/// replaced file's mode that cannot be given refuses the replace
/// (`PermissionsNotKept`), so the old file is kept; a new file's default
/// that cannot be given leaves it owner-only (`0o600`) with a warning, never
/// wider. `None`: no default could be read, and its warning is recorded.
fn give_mode(
    file: &File,
    mode: Option<FinalMode>,
    warnings: &mut Vec<WriteWarning>,
) -> Result<(), ConfineError> {
    let Some(mode) = mode else {
        return Ok(());
    };
    let (FinalMode::Kept(bits) | FinalMode::Default(bits)) = mode;
    let given = permission_copy_fault()
        .and_then(|()| file.set_permissions(std::fs::Permissions::from_mode(bits)));
    match (mode, given) {
        (_, Ok(())) => Ok(()),
        (FinalMode::Kept(_), Err(error)) => Err(ConfineError::PermissionsNotKept(error)),
        (FinalMode::Default(_), Err(error)) => {
            warnings.push(WriteWarning::LeftPrivate(ConfineError::Io(error)));
            Ok(())
        }
    }
}

/// The mode a plain create of a file in `folder` gives (the umask and the
/// folder's default ACL applied), read from an empty probe file made and
/// removed there: the umask cannot be read without changing it for the
/// whole process.
fn default_mode(
    folder: &Folder,
    name: &OsStr,
    notes: &mut Vec<io::Error>,
) -> Result<u32, ConfineError> {
    let (probe, probe_name) = create_temp(folder, name, 0o666)?;
    let mode = probe
        .metadata()
        .map(|meta| meta.permissions().mode() & 0o7777);
    drop(probe);
    if let Err(error) = probe_name.remove() {
        notes.push(error);
    }
    mode.map_err(ConfineError::from_io)
}

/// A temporary file in a held folder, removed when dropped unless it landed
/// or was removed: a write that returns early or unwinds leaves none behind.
struct Temp<'a> {
    folder: &'a Folder,
    name: CString,
    armed: bool,
}

impl Temp<'_> {
    fn name(&self) -> &CStr {
        &self.name
    }

    /// It was renamed over its target: nothing is left to remove.
    fn landed(mut self) {
        self.armed = false;
    }

    /// Remove it now, the failure for the caller to note.
    fn remove(mut self) -> io::Result<()> {
        self.armed = false;
        unlink_at(self.folder, &self.name)
    }
}

impl Drop for Temp<'_> {
    fn drop(&mut self) {
        if self.armed {
            // Best effort on an early return or an unwind: there is no
            // caller left to note a failure to.
            let _unlinked = unlink_at(self.folder, &self.name);
        }
    }
}

/// The bytes in a new temporary file in `folder`, private while they are
/// written, then given `mode` (as [`give_mode`] says) and synced.
fn write_temp<'a>(
    folder: &'a Folder,
    name: &OsStr,
    bytes: &[u8],
    mode: Option<FinalMode>,
    notes: &mut Vec<io::Error>,
    warnings: &mut Vec<WriteWarning>,
) -> Result<Temp<'a>, Unwritten> {
    let (mut file, temp) = create_temp(folder, name, PRIVATE)?;
    temp_created();
    let written = file
        .write_all(bytes)
        .map_err(ConfineError::from_io)
        .and_then(|()| give_mode(&file, mode, warnings))
        .and_then(|()| file.sync_all().map_err(ConfineError::from_io));
    drop(file);
    if let Err(cause) = written {
        if let Err(stray) = temp.remove() {
            notes.push(stray);
        }
        return Err(Unwritten {
            cause,
            notes: std::mem::take(notes),
        });
    }
    Ok(temp)
}

/// Refuse to land unless the held folder is still the folder at `path` and
/// still inside the root.
fn still_in_place(root: &Root, folder: &Folder, path: &Path) -> Result<(), ConfineError> {
    before_land();
    let held = folder.handle.metadata().map_err(ConfineError::from_io)?;
    let named = std::fs::metadata(path)
        .ok()
        .map(|meta| (meta.dev(), meta.ino()));
    let inside = walks_up_to(&folder.handle, root.id).map_err(ConfineError::from_io)?;
    if named == Some((held.dev(), held.ino())) && inside {
        Ok(())
    } else {
        Err(ConfineError::MissingParentDir)
    }
}

/// Link `temp` in as `target` without replacing anything there; where the
/// file system has no hard links, claim the name with an exclusive create
/// and rename over the claim (`Landing::New` says what a reader can see).
fn link_new(
    folder: &Folder,
    temp: &CStr,
    target: &CStr,
    notes: &mut Vec<io::Error>,
) -> Result<(), ConfineError> {
    let fd = folder.handle.as_raw_fd();
    // SAFETY: the folder handle is open and both names are valid C strings.
    let done = unsafe { libc::linkat(fd, temp.as_ptr(), fd, target.as_ptr(), 0) };
    if done == 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    if !error
        .raw_os_error()
        .is_some_and(|code| NO_HARD_LINKS.contains(&code))
    {
        return Err(ConfineError::from_io(error));
    }
    let claim = libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC;
    drop(openat(&folder.handle, target, claim, 0o666).map_err(ConfineError::from_io)?);
    rename_at(folder, temp, target).map_err(|error| {
        if let Err(claim) = unlink_at(folder, target) {
            notes.push(claim);
        }
        ConfineError::from_io(error)
    })
}

/// A new, empty file in `folder` under a temporary name for `name`, created
/// with `mode` (the umask applied).
fn create_temp<'a>(
    folder: &'a Folder,
    name: &OsStr,
    mode: libc::c_uint,
) -> Result<(File, Temp<'a>), ConfineError> {
    let flags = libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC;
    for _ in 0..TEMP_ATTEMPTS {
        let temp = c_name(&temp_name(name))?;
        match openat(&folder.handle, &temp, flags, mode) {
            Ok(file) => {
                let temp = Temp {
                    folder,
                    name: temp,
                    armed: true,
                };
                return Ok((file, temp));
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(ConfineError::from_io(error)),
        }
    }
    Err(ConfineError::Io(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free temporary file name",
    )))
}

fn c_name(name: &OsStr) -> Result<CString, ConfineError> {
    CString::new(name.as_bytes()).map_err(|_| ConfineError::UnsupportedName)
}

/// `ELOOP` from an `O_NOFOLLOW` open: a link at the name.
fn link_refused(error: io::Error) -> ConfineError {
    if error.raw_os_error() == Some(libc::ELOOP) {
        ConfineError::Link
    } else {
        ConfineError::from_io(error)
    }
}

/// What is at `name` in `folder`, the link itself if it is one; `None` when
/// nothing is.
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

/// Remove `name` from `folder`.
fn unlink_at(folder: &Folder, name: &CStr) -> io::Result<()> {
    // SAFETY: the folder handle is open and `name` is a valid C string.
    let done = unsafe { libc::unlinkat(folder.handle.as_raw_fd(), name.as_ptr(), 0) };
    if done == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}
