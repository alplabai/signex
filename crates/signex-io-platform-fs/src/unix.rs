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
use std::io;
use std::os::fd::AsRawFd as _;
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::{MetadataExt as _, OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};

use crate::files::WriteOpen;
use crate::handle::openat;
use crate::root::{
    Entry, Landing, Parent, Root, TEMP_ATTEMPTS, TempName, Unwritten, WriteWarning, Written,
    before_land, before_mode, permission_copy_fault, read_capped, temp_created,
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
/// `EXDEV` for a mount that refuses links): a new file there answers
/// `NoReplaceUnsupported`. Any other error, `EEXIST` among them, fails the
/// write as itself.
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
/// inside the root; a move after that check is not seen (module doc, B6).
pub(crate) fn create_folder(
    root: &Root,
    folder: &Folder,
    path: &Path,
    name: &OsStr,
) -> Result<Folder, ConfineError> {
    make_or_keep(root, folder, path, name).map(|(child, _)| child)
}

/// [`create_folder`], saying whether this call made the folder.
pub(crate) fn make_folder(
    root: &Root,
    folder: &Folder,
    path: &Path,
    name: &OsStr,
) -> Result<bool, ConfineError> {
    make_or_keep(root, folder, path, name).map(|(_, made)| made)
}

fn make_or_keep(
    root: &Root,
    folder: &Folder,
    path: &Path,
    name: &OsStr,
) -> Result<(Folder, bool), ConfineError> {
    let c = c_name(name)?;
    still_in_place(root, folder, path)?;
    // SAFETY: the folder handle is open and `c` is a valid C string.
    let made = unsafe { libc::mkdirat(folder.handle.as_raw_fd(), c.as_ptr(), 0o777) } == 0;
    if !made {
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::AlreadyExists {
            return Err(ConfineError::from_io(error));
        }
    }
    Ok((open_child(folder, name, &c)?, made))
}

/// Remove the file `name` in `folder` (found at `path`) when `is_same` says
/// so of its bytes and the name still is the file that was read. The check
/// and the unlink are two calls (the limit [`Temp`] states).
pub(crate) fn remove_file_if(
    root: &Root,
    folder: &Folder,
    path: &Path,
    name: &OsStr,
    max_bytes: u64,
    is_same: impl FnOnce(&[u8]) -> bool,
) -> Result<bool, ConfineError> {
    let file = open_file(folder, name)?;
    let meta = file.metadata().map_err(ConfineError::from_io)?;
    // A FIFO or device swapped in after the entry check reads no bytes, which
    // a judge may take for an empty file: only a regular file is judged.
    if !meta.is_file() {
        return Err(ConfineError::NotAFile);
    }
    if !is_same(&read_capped(file, max_bytes)?) {
        return Ok(false);
    }
    still_in_place(root, folder, path)?;
    let c = c_name(name)?;
    match stat_at(folder, &c).map_err(ConfineError::from_io)? {
        Some(stat) if same_file(&stat, (meta.dev(), meta.ino())) => unlink_at(folder, &c)
            .map(|()| true)
            .map_err(ConfineError::from_io),
        _ => Ok(false),
    }
}

/// Remove the folder `name` in `folder` (found at `path`) when it is empty.
pub(crate) fn remove_empty_folder(
    root: &Root,
    folder: &Folder,
    path: &Path,
    name: &OsStr,
) -> Result<bool, ConfineError> {
    let c = c_name(name)?;
    still_in_place(root, folder, path)?;
    // SAFETY: the folder handle is open and `c` is a valid C string.
    let done = unsafe { libc::unlinkat(folder.handle.as_raw_fd(), c.as_ptr(), libc::AT_REMOVEDIR) };
    if done == 0 {
        return Ok(true);
    }
    let error = io::Error::last_os_error();
    match error.kind() {
        // Some systems answer `EEXIST` for a folder that holds something.
        io::ErrorKind::DirectoryNotEmpty
        | io::ErrorKind::AlreadyExists
        | io::ErrorKind::NotFound => Ok(false),
        _ => Err(ConfineError::from_io(error)),
    }
}

/// Open the folder `name` in the held root, never through a link and never
/// made: nothing there is `NotFound`, a link `Link`, anything else
/// `NotAFile`.
pub(crate) fn open_folder_in(root: &Root, name: &OsStr) -> Result<Folder, ConfineError> {
    let held = Folder {
        handle: root.handle.try_clone().map_err(ConfineError::from_io)?,
    };
    open_child(&held, name, &c_name(name)?)
}

/// Whether two held folders are the same folder.
pub(crate) fn same_folder(one: &Folder, other: &Folder) -> Result<bool, ConfineError> {
    let one = one.handle.metadata().map_err(ConfineError::from_io)?;
    let other = other.handle.metadata().map_err(ConfineError::from_io)?;
    Ok((one.dev(), one.ino()) == (other.dev(), other.ino()))
}

/// Open the folder `name` (`c`) in `folder`, never through a link.
fn open_child(folder: &Folder, name: &OsStr, c: &CStr) -> Result<Folder, ConfineError> {
    let flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
    match openat(&folder.handle, c, flags, 0) {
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

/// Open `name` in `folder` (found at `path`) to write as `open` says,
/// created `0o600` when missing, never through a link and never a file with
/// another name; the held folder is first checked to be still at `path`,
/// inside the root. Nothing is written or synced here.
pub(crate) fn open_to_write(
    root: &Root,
    folder: &Folder,
    path: &Path,
    name: &OsStr,
    open: WriteOpen,
) -> Result<File, ConfineError> {
    still_in_place(root, folder, path)?;
    let c = c_name(name)?;
    let access = match open {
        WriteOpen::Append => libc::O_WRONLY | libc::O_APPEND,
        // A lock on a network file system needs a descriptor open to write.
        WriteOpen::Lock => libc::O_RDWR,
    };
    let flags = access | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC;
    // Open what is there; only where nothing is, create it exclusively.
    let file = match openat(&folder.handle, &c, flags, 0) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let create = flags | libc::O_CREAT | libc::O_EXCL;
            openat(&folder.handle, &c, create, PRIVATE).map_err(link_refused)?
        }
        Err(error) => return Err(link_refused(error)),
    };
    let meta = file.metadata().map_err(ConfineError::from_io)?;
    if !meta.is_file() {
        return Err(ConfineError::NotAFile);
    }
    require_one_link(&file)?;
    Ok(file)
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
        RenameLanding::NoReplace => move_no_replace(&from.held, &old, &to.held, &new)?,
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

/// Move `old` to `new` only where nothing is: the platform's rename that
/// never replaces, else (NFS on Linux, musl) a hard link and the removal of
/// the old name. An old name that cannot go takes the new one back.
fn move_no_replace(from: &Folder, old: &CStr, to: &Folder, new: &CStr) -> Result<(), ConfineError> {
    if matches!(link_new(from, old, to, new)?, Landed::Moved) {
        return Ok(());
    }
    unlink_at(from, old).map_err(|error| match unlink_at(to, new) {
        Ok(()) => ConfineError::from_io(error),
        Err(left) => ConfineError::Io(io::Error::other(format!(
            "{error}; the file now has both names ({left})"
        ))),
    })
}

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

/// Refuse a file with a second name: it can be a hard link to a file kept
/// outside the root.
pub(crate) fn require_one_link(file: &File) -> Result<(), ConfineError> {
    if file.metadata().map_err(ConfineError::from_io)?.nlink() == 1 {
        Ok(())
    } else {
        Err(ConfineError::Link)
    }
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
/// file: renamed over the name, or for [`Landing::New`] put in by a
/// create-only primitive (`link_new`). The held folder is checked to be still at `path`
/// right before it lands; a move after that check still lands the file in
/// the moved folder (module doc, B6).
pub(crate) fn write(
    root: &Root,
    folder: &Folder,
    path: &Path,
    name: &OsStr,
    bytes: &mut dyn io::Read,
    landing: Landing,
    temp_named: TempName<'_>,
) -> Result<Written, Unwritten> {
    let target = c_name(name)?;
    let mut notes = Vec::new();
    let mut warnings = Vec::new();
    before_mode();
    #[allow(
        clippy::useless_conversion,
        reason = "mode_t is u32 on Linux and u16 on macOS"
    )]
    let mode = match stat_at(folder, &target).map_err(ConfineError::from_io)? {
        // Kept only from a regular file: a name swapped since the check for
        // a link (whose mode reads 0o777) or anything else is refused.
        Some(stat) if stat.st_mode & libc::S_IFMT == libc::S_IFLNK => {
            return Err(ConfineError::Link.into());
        }
        Some(stat) if stat.st_mode & libc::S_IFMT != libc::S_IFREG => {
            return Err(ConfineError::NotAFile.into());
        }
        // Permission bits only: setuid, setgid and sticky are never carried
        // onto bytes this write made.
        Some(stat) => {
            let bits = u32::from(stat.st_mode & 0o777);
            Some(match landing {
                Landing::ReplaceWhereModesAreFixed => FinalMode::KeptOrNarrower(bits),
                Landing::Replace | Landing::New => FinalMode::Kept(bits),
            })
        }
        None => match default_mode(folder, name, &mut notes) {
            Ok(mode) => Some(FinalMode::Default(mode)),
            Err(cause) => {
                warnings.push(WriteWarning::LeftPrivate(cause));
                None
            }
        },
    };
    let written = (&mut notes, &mut warnings);
    let temp = write_temp(folder, (name, temp_named), bytes, mode, written)?;
    let landed = still_in_place(root, folder, path).and_then(|()| {
        if landing == Landing::New {
            link_new(folder, temp.name(), folder, &target)
        } else {
            rename_at(folder, temp.name(), &target)
                .map(|()| Landed::Moved)
                .map_err(ConfineError::from_io)
        }
    });
    // Moved, the temporary name is gone; linked, it is a second name of the
    // new file; failed, it is left: in the last two it goes.
    match landed {
        Ok(Landed::Moved) => temp.landed(),
        Ok(Landed::Linked) | Err(_) => {
            if let Err(error) = temp.remove() {
                notes.push(error);
            }
        }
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
    /// [`Self::Kept`], but where the volume refuses to set a mode the one
    /// the new file has stands when it is no wider, with a warning.
    KeptOrNarrower(u32),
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
    let (FinalMode::Kept(bits) | FinalMode::KeptOrNarrower(bits) | FinalMode::Default(bits)) = mode;
    let given = permission_copy_fault()
        .and_then(|()| file.set_permissions(std::fs::Permissions::from_mode(bits)));
    match (mode, given) {
        (_, Ok(())) => Ok(()),
        (FinalMode::KeptOrNarrower(_), Err(error)) if volume_refuses_modes(&error) => {
            if !is_no_wider(file, bits)? {
                return Err(ConfineError::PermissionsNotKept(io::Error::other(
                    "the volume sets no permissions, and the new file would be open to more people than the old one",
                )));
            }
            warnings.push(WriteWarning::ModeNotKept(error));
            Ok(())
        }
        (FinalMode::Kept(_) | FinalMode::KeptOrNarrower(_), Err(error)) => {
            Err(ConfineError::PermissionsNotKept(error))
        }
        (FinalMode::Default(_), Err(error)) => {
            warnings.push(WriteWarning::LeftPrivate(ConfineError::Io(error)));
            Ok(())
        }
    }
}

/// Whether a failed mode change of a file this write made is the volume
/// saying it sets no modes, not a failure of the storage.
fn volume_refuses_modes(error: &io::Error) -> bool {
    const REFUSALS: [i32; 6] = [
        libc::EPERM,
        libc::EACCES,
        libc::ENOSYS,
        libc::ENOTSUP,
        libc::EOPNOTSUPP,
        libc::EINVAL,
    ];
    error
        .raw_os_error()
        .is_some_and(|code| REFUSALS.contains(&code))
}

/// Whether the mode `file` has now lets nobody do more than `bits` does.
fn is_no_wider(file: &File, bits: u32) -> Result<bool, ConfineError> {
    let has = file.metadata().map_err(ConfineError::from_io)?;
    Ok(has.permissions().mode() & 0o777 & !bits == 0)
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
    let probe = create_temp(folder, name, 0o666, TempName::Fresh)?;
    let mode = probe
        .file
        .metadata()
        .map(|meta| meta.permissions().mode() & 0o7777);
    if let Err(error) = probe.remove() {
        notes.push(error);
    }
    mode.map_err(ConfineError::from_io)
}

/// A temporary file in a held folder, removed when dropped unless it landed
/// or was removed: a write that returns early or unwinds leaves none behind.
/// Only a name that is still this file (same device and inode) is removed;
/// the file stays open until then, so its inode cannot be reused meanwhile.
/// Limit: the check and the unlink are two calls, so a file another process
/// renames onto this write's own temporary name (predictable:
/// `<name>.<pid>-<counter>.tmp`) between them is deleted. The cleanup never
/// touches the target name: a new file lands create-only, a replace by
/// rename.
struct Temp<'a> {
    folder: &'a Folder,
    name: CString,
    /// Open until the name is removed or landed (fields drop after `drop`).
    file: File,
    /// The device and inode the file had when it was created.
    id: Identity,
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
        self.unlink_own()
    }

    /// Unlink the name only while it is still this file.
    fn unlink_own(&self) -> io::Result<()> {
        match stat_at(self.folder, &self.name)? {
            Some(stat) if same_file(&stat, self.id) => unlink_at(self.folder, &self.name),
            Some(_) => Err(io::Error::other(
                "the temporary name now holds another file; it was left alone",
            )),
            None => Ok(()),
        }
    }
}

impl Drop for Temp<'_> {
    fn drop(&mut self) {
        if self.armed {
            // Best effort on an early return or an unwind: there is no
            // caller left to note a failure to.
            let _unlinked = self.unlink_own();
        }
    }
}

/// Whether `stat` is the file with device and inode `id`.
#[allow(
    clippy::useless_conversion,
    clippy::unnecessary_cast,
    reason = "dev_t and ino_t differ in width between Linux and macOS"
)]
fn same_file(stat: &libc::stat, id: Identity) -> bool {
    (stat.st_dev as u64, stat.st_ino as u64) == id
}

/// The bytes in a new temporary file in `folder`, private while they are
/// written, then given `mode` (as [`give_mode`] says) and synced.
fn write_temp<'a>(
    folder: &'a Folder,
    (name, temp_named): (&OsStr, TempName<'_>),
    bytes: &mut dyn io::Read,
    mode: Option<FinalMode>,
    (notes, warnings): (&mut Vec<io::Error>, &mut Vec<WriteWarning>),
) -> Result<Temp<'a>, Unwritten> {
    let mut temp = create_temp(folder, name, PRIVATE, temp_named)?;
    temp_created();
    let written = io::copy(bytes, &mut temp.file)
        .map(drop)
        .map_err(ConfineError::from_io)
        .and_then(|()| give_mode(&temp.file, mode, warnings))
        .and_then(|()| temp.file.sync_all().map_err(ConfineError::from_io));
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
    // Gone from `path` is a moved folder; any other failure (no access, a
    // stale handle) keeps its own kind.
    let named = match std::fs::metadata(path) {
        Ok(meta) => Some((meta.dev(), meta.ino())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(ConfineError::from_io(error)),
    };
    let inside = walks_up_to(&folder.handle, root.id).map_err(ConfineError::from_io)?;
    if named == Some((held.dev(), held.ino())) && inside {
        Ok(())
    } else {
        Err(ConfineError::MissingParentDir)
    }
}

// Set in a test, the platform's exclusive rename, or hard links, count as
// unsupported for the next new file, so each fallback can be seen.
#[cfg(test)]
thread_local! {
    pub(crate) static FORCE_NO_RENAME_EXCL: std::cell::Cell<bool> =
        const { std::cell::Cell::new(false) };
    pub(crate) static FORCE_NO_HARD_LINKS: std::cell::Cell<bool> =
        const { std::cell::Cell::new(false) };
}

/// Whether the test hook `flag` is set (and clears it); never outside tests.
#[cfg(test)]
fn unsupported_in_test(flag: &'static std::thread::LocalKey<std::cell::Cell<bool>>) -> bool {
    flag.with(|set| set.replace(false))
}

#[cfg(not(test))]
fn unsupported_in_test<T>(_flag: &T) -> bool {
    false
}

#[cfg(not(test))]
const FORCE_NO_RENAME_EXCL: () = ();
#[cfg(not(test))]
const FORCE_NO_HARD_LINKS: () = ();

/// How a new file landed: its temporary name moved to the target, or the
/// target linked to it (the temporary name still to remove).
enum Landed {
    Moved,
    Linked,
}

/// Put `temp` in as `target` only where nothing is, with a primitive that
/// is create-only by itself (write-ledger.md, B7): the platform's rename that
/// never replaces, else a hard link (`linkat`, which fails on any name
/// there). A file system with neither answers `NoReplaceUnsupported`; there
/// is no claim-then-rename fallback, which could replace a file another
/// program put at the name.
fn link_new(
    from: &Folder,
    temp: &CStr,
    to: &Folder,
    target: &CStr,
) -> Result<Landed, ConfineError> {
    let (from_fd, to_fd) = (from.handle.as_raw_fd(), to.handle.as_raw_fd());
    let renamed = if unsupported_in_test(&FORCE_NO_RENAME_EXCL) {
        Err(ConfineError::NoReplaceUnsupported)
    } else {
        rename_no_replace(from_fd, temp, to_fd, target)
    };
    match renamed {
        Ok(()) => return Ok(Landed::Moved),
        Err(ConfineError::NoReplaceUnsupported) => {}
        Err(other) => return Err(other),
    }
    if unsupported_in_test(&FORCE_NO_HARD_LINKS) {
        return Err(ConfineError::NoReplaceUnsupported);
    }
    // SAFETY: the folder handles are open and both names are valid C strings.
    let done = unsafe { libc::linkat(from_fd, temp.as_ptr(), to_fd, target.as_ptr(), 0) };
    if done == 0 {
        return Ok(Landed::Linked);
    }
    let error = io::Error::last_os_error();
    if error
        .raw_os_error()
        .is_some_and(|code| NO_HARD_LINKS.contains(&code))
    {
        Err(ConfineError::NoReplaceUnsupported)
    } else {
        Err(ConfineError::from_io(error))
    }
}

/// A new, empty file in `folder` under a temporary name for `name`, created
/// with `mode` (the umask applied).
fn create_temp<'a>(
    folder: &'a Folder,
    name: &OsStr,
    mode: libc::c_uint,
    temp_named: TempName<'_>,
) -> Result<Temp<'a>, ConfineError> {
    let flags = libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC;
    for _ in 0..TEMP_ATTEMPTS {
        let temp = c_name(&temp_named.for_target(name))?;
        match openat(&folder.handle, &temp, flags, mode) {
            Ok(file) => {
                let id = match identity(&file) {
                    Ok(id) => id,
                    Err(cause) => {
                        // Made by this call a moment ago: it is ours to remove.
                        let _unlinked = unlink_at(folder, &temp);
                        return Err(cause);
                    }
                };
                return Ok(Temp {
                    folder,
                    name: temp,
                    file,
                    id,
                    armed: true,
                });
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
