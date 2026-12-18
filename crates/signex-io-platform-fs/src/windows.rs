//! Windows: Windows has no `openat`. The folder is opened and held without
//! `FILE_SHARE_DELETE`, so it cannot be renamed, moved or replaced (by a
//! junction, say) while it is held, and its final path, as the system
//! resolves the opened handle, must lie inside the root. The file is opened
//! with `FILE_FLAG_OPEN_REPARSE_POINT` (a link is opened as itself and
//! refused) and its own final path must lie in the held folder; a write's
//! temporary file is checked the same way before anything is written to it.
//!
//! The root is not held between uses, so a bound root never stops the
//! person from renaming the root folder or its parent (decided
//! 2026-12-17, Hakan). It is bound by its volume serial and 128-bit file id,
//! taken once when the configurator opened it; each use opens what is at
//! the root's path (a junction there opened as itself) and refuses it unless
//! it is that same folder, so a root renamed away, or renamed and replaced,
//! is not followed. A write checks it again once its folder is held.
//!
//! A folder is held only during an active operation (decided 2026-12-17,
//! Hakan). A rename of the root folder or its parent is free while
//! nothing is running; it may be refused for the length of one operation
//! that holds a folder below it (a write, an append, a rename, making
//! folders, `open_read`'s folder hold); no duration is promised, since a
//! write to a slow disk or a network drive takes as long as it takes. Once
//! the operation lands, fails or is cancelled its handles are released, and
//! the rename is free again. A file `open_read` returns is the caller's
//! handle: while it is open, a rename of its folder or an ancestor is
//! expected to be refused, as for any open file on Windows. A volume
//! without stable file ids (FAT, exFAT) binds no root (`identity`). The
//! Windows tests in `tests_windows.rs` pin each of these
//! (`docs/architecture/confine-freeze.md`, "Windows binding").
//!
//! The temporary file is opened with no sharing, so no other process opens
//! it before its DACL and bytes are in. A replace keeps the replaced file's
//! DACL: it is copied to the temporary file before any byte is written, and
//! a DACL that cannot be read or copied refuses the replace
//! (`ConfineError::PermissionsNotKept`) and leaves the old file as it was;
//! a default DACL is never used in its place.

use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io::{self, Write as _};
use std::os::windows::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};

use crate::root::{
    Entry, Parent, Root, TEMP_ATTEMPTS, Unwritten, Written, before_hold, before_land,
    before_reopen, permission_copy_fault, temp_created, temp_name,
};
use crate::windows_dacl::Dacl;
use crate::windows_handle::{
    BACKUP_SEMANTICS, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_READ_ATTRIBUTES,
    FILE_SHARE_DELETE, FILE_SHARE_NONE, FILE_SHARE_READ, FILE_SHARE_WRITE, GENERIC_WRITE,
    OPEN_REPARSE_POINT, READ_CONTROL, WRITE_DAC, attribute_tag, file_id, final_path, information,
    move_no_replace, volume_flags, volume_guid,
};
use crate::{ConfineError, RenameLanding};
use crate::{
    keeps_file_ids, makes_no_hard_links, opens_by_file_id, query_unsupported, reparse_is_a_link,
};

/// An opened folder that was found inside the root, held while it is used.
pub(crate) struct Folder {
    path: PathBuf,
    /// The folder's final path as the system resolved the held handle.
    resolved: PathBuf,
    _held: File,
}

/// A folder's identity: its volume serial and 128-bit file id, and its
/// volume's GUID path, since a cloned volume can carry the same serial.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Identity {
    serial: u64,
    file: [u8; 16],
    volume: String,
}

/// The identity of an opened folder, on a volume that says it opens files
/// by id (`FILE_SUPPORTS_OPEN_BY_FILE_ID`), checked before any id is asked
/// for. That flag is a necessary condition, not proof: elsewhere (FAT,
/// exFAT, a share that does not say so), or where a query is not supported
/// there, the root is refused (`NoStableIdentity`), never bound to an id
/// that may name another folder.
pub(crate) fn identity(handle: &File) -> Result<Identity, ConfineError> {
    let flags = volume_flags(handle).map_err(no_identity_where_unsupported)?;
    if !opens_by_file_id(flags) {
        return Err(ConfineError::NoStableIdentity);
    }
    let found = found_identity(handle)?;
    if keeps_file_ids(flags, &found.file) {
        Ok(found)
    } else {
        Err(ConfineError::NoStableIdentity)
    }
}

/// The identity the opened `handle` has now, as [`identity`] takes it but
/// without the volume check (done once, when the root was bound).
fn found_identity(handle: &File) -> Result<Identity, ConfineError> {
    let (serial, file) = file_id(handle).map_err(no_identity_where_unsupported)?;
    // A volume with no GUID path (a network share answers
    // ERROR_PATH_NOT_FOUND) cannot be told from a clone: no stable identity.
    let volume = volume_guid(handle).map_err(|error| {
        if error
            .raw_os_error()
            .is_none_or(|code| query_unsupported(code) || code == 3)
        {
            ConfineError::NoStableIdentity
        } else {
            ConfineError::from_io(error)
        }
    })?;
    Ok(Identity {
        serial,
        file,
        volume,
    })
}

/// A query the volume does not support is no stable identity; any other
/// failure keeps its own kind.
fn no_identity_where_unsupported(error: io::Error) -> ConfineError {
    if error.raw_os_error().is_some_and(query_unsupported) {
        ConfineError::NoStableIdentity
    } else {
        ConfineError::from_io(error)
    }
}

/// The held folder `folder`, found at `path`, as a root of its own: its
/// identity is taken and the handle released, as [`Root::open`] does.
pub(crate) fn into_root(folder: Folder, path: PathBuf) -> Result<Root, ConfineError> {
    let id = identity(&folder._held)?;
    Ok(Root { path, id })
}

/// Make the folder `name` in `folder` (kept when it is there), then open and
/// hold it as itself: a link at the name is refused, and its final path must
/// lie in `folder`. The held folder cannot be renamed while held, so there
/// is no moved-folder check here (Unix needs one).
pub(crate) fn create_folder(
    _root: &Root,
    folder: &Folder,
    _path: &Path,
    name: &OsStr,
) -> Result<Folder, ConfineError> {
    let path = folder.path.join(name);
    match std::fs::create_dir(&path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(ConfineError::from_io(error)),
    }
    let held = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT)
        .open(&path)
        .map_err(ConfineError::from_io)?;
    let (attributes, tag) = attribute_tag(&held).map_err(ConfineError::from_io)?;
    if reparse_is_a_link(attributes, tag) {
        return Err(ConfineError::Link);
    }
    if attributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
        return Err(ConfineError::NotAFile);
    }
    let resolved = final_path(&held).map_err(ConfineError::from_io)?;
    if !resolved.starts_with(&folder.resolved) {
        return Err(ConfineError::Link);
    }
    Ok(Folder {
        path,
        resolved,
        _held: held,
    })
}

/// Append `bytes` to `name` in `folder`, created when missing (the folder's
/// inherited DACL), never through a link or to a file with another link,
/// and sync them. Only the first open, of the name itself
/// (`FILE_FLAG_OPEN_REPARSE_POINT`), may create, and it creates in the held
/// folder, which cannot be renamed while held; that handle is checked to lie
/// in the folder before anything else happens.
pub(crate) fn append(
    _root: &Root,
    folder: &Folder,
    _path: &Path,
    name: &OsStr,
    bytes: &[u8],
) -> Result<(), ConfineError> {
    let path = folder.path.join(name);
    let mut options = OpenOptions::new();
    options.append(true).share_mode(FILE_SHARE_READ);
    let itself = options
        .clone()
        .create(true)
        .custom_flags(OPEN_REPARSE_POINT)
        .open(&path)
        .map_err(ConfineError::from_io)?;
    require_in(folder, &itself)?;
    let (attributes, tag) = attribute_tag(&itself).map_err(ConfineError::from_io)?;
    if reparse_is_a_link(attributes, tag) {
        return Err(ConfineError::Link);
    }
    if attributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
        return Err(ConfineError::NotAFile);
    }
    // Another reparse point (a cloud-file placeholder) is opened again so the
    // system serves it, as `open_file` does: never created, and only the file
    // the first handle opened.
    let mut file = if attributes & FILE_ATTRIBUTE_REPARSE_POINT == 0 {
        itself
    } else {
        reopen_same(itself, &path, &options)?
    };
    require_in(folder, &file)?;
    require_one_link(&file)?;
    file.write_all(bytes)
        .and_then(|()| file.sync_data())
        .map_err(ConfineError::from_io)
}

/// Open `path` again with `options`, which never create (`OPEN_EXISTING`),
/// once `first` is closed, and refuse what opens unless it is the file
/// `first` was (same volume serial and file id): a name swapped in between
/// is refused, and nothing is made where it points.
pub(crate) fn reopen_same(
    first: File,
    path: &Path,
    options: &OpenOptions,
) -> Result<File, ConfineError> {
    let was = file_id(&first).map_err(ConfineError::from_io)?;
    drop(first);
    before_reopen();
    let again = options.open(path).map_err(ConfineError::from_io)?;
    if file_id(&again).map_err(ConfineError::from_io)? == was {
        Ok(again)
    } else {
        Err(ConfineError::Link)
    }
}

/// Refuse a file with more than one name: a hard link can name a file kept
/// outside the root.
fn require_one_link(file: &File) -> Result<(), ConfineError> {
    let links = information(file)
        .map_err(ConfineError::from_io)?
        .nNumberOfLinks;
    if links == 1 {
        Ok(())
    } else {
        Err(ConfineError::Link)
    }
}

/// Rename `from`'s name to `to`'s while both folders are held, so neither
/// can be moved under the rename (no moved-folder check needed, unlike Unix).
pub(crate) fn rename(
    _root: &Root,
    from: &Parent<'_>,
    to: &Parent<'_>,
    landing: RenameLanding,
) -> Result<Written, ConfineError> {
    let (old, new) = (from.held.path.join(from.name), to.held.path.join(to.name));
    match landing {
        RenameLanding::Replace => std::fs::rename(old, new),
        RenameLanding::NoReplace => move_no_replace(&old, &new),
    }
    .map_err(ConfineError::from_io)?;
    Ok(Written::default())
}

/// Open the root folder at `path` (already resolved), with delete sharing,
/// to take its identity; the handle is not kept.
pub(crate) fn open_root(path: &Path) -> Result<File, ConfineError> {
    let held = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(BACKUP_SEMANTICS)
        .open(path)
        .map_err(ConfineError::from_io)?;
    let attributes = information(&held)
        .map_err(ConfineError::from_io)?
        .dwFileAttributes;
    if attributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
        return Err(ConfineError::NotAFile);
    }
    Ok(held)
}

/// Refuse the root unless the object at its path (a junction opened as
/// itself, with delete sharing so this open blocks no rename) is the folder
/// bound when the root was opened: same volume serial, 128-bit file id and
/// volume GUID. Gone from there is `MissingParentDir`, anything else there
/// (another folder, a junction, the same ids on a cloned volume) is
/// `Outside`.
pub(crate) fn root_in_place(root: &Root) -> Result<(), ConfineError> {
    let at_path = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT)
        .open(&root.path)
        .map_err(|_| not_at_path(&root.path))?;
    if found_identity(&at_path)? == root.id {
        Ok(())
    } else {
        Err(ConfineError::Outside)
    }
}

/// Why the bound root is not at `path`: nothing there is `MissingParentDir`,
/// something else there is `Outside`.
fn not_at_path(path: &Path) -> ConfineError {
    match std::fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => ConfineError::MissingParentDir,
        _ => ConfineError::Outside,
    }
}

/// Open and hold `folder` (links on the way followed) and refuse it unless
/// the bound root is still where it was opened and the folder opened lies
/// inside it. The root is checked again once the folder is held: from then
/// on, for this write, no ancestor of the folder can be renamed, so a root
/// swapped between the first check and the hold is caught.
pub(crate) fn open_folder(root: &Root, folder: &Path) -> Result<Folder, ConfineError> {
    root_in_place(root)?;
    before_hold();
    let held = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(BACKUP_SEMANTICS)
        .open(folder)
        .map_err(ConfineError::from_io)?;
    root_in_place(root)?;
    let attributes = information(&held)
        .map_err(ConfineError::from_io)?
        .dwFileAttributes;
    if attributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
        return Err(ConfineError::Outside);
    }
    let resolved = final_path(&held).map_err(ConfineError::from_io)?;
    if !resolved.starts_with(&root.path) {
        return Err(ConfineError::Outside);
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
/// `FILE_FLAG_OPEN_REPARSE_POINT`, so the system serves its bytes; that
/// second open must find the same file, and the final-path check on it
/// decides.
pub(crate) fn open_file(folder: &Folder, name: &OsStr) -> Result<File, ConfineError> {
    let path = folder.path.join(name);
    let mut options = OpenOptions::new();
    options.read(true);
    let itself = options
        .clone()
        .custom_flags(OPEN_REPARSE_POINT)
        .open(&path)
        .map_err(|error| folder_is_not_a_file(&path, error))?;
    let (attributes, tag) = attribute_tag(&itself).map_err(ConfineError::from_io)?;
    if reparse_is_a_link(attributes, tag) {
        return Err(ConfineError::Link);
    }
    if attributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
        return Err(ConfineError::NotAFile);
    }
    let file = if attributes & FILE_ATTRIBUTE_REPARSE_POINT == 0 {
        itself
    } else {
        reopen_same(itself, &path, &options)?
    };
    require_in(folder, &file)?;
    Ok(file)
}

/// A file open of a folder fails as access denied (no backup semantics are
/// asked for, so no privilege can widen the open): a folder link there is
/// `Link`, a plain folder `NotAFile`, as on Unix. Any other failure keeps its
/// own kind.
fn folder_is_not_a_file(path: &Path, error: io::Error) -> ConfineError {
    if error.kind() != io::ErrorKind::PermissionDenied {
        return ConfineError::from_io(error);
    }
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => ConfineError::Link,
        Ok(meta) if meta.is_dir() => ConfineError::NotAFile,
        _ => ConfineError::from_io(error),
    }
}

/// What is at `name` in `folder`, the link itself if it is one.
pub(crate) fn entry(folder: &Folder, name: &OsStr) -> Result<Entry, ConfineError> {
    match std::fs::symlink_metadata(folder.path.join(name)) {
        Ok(meta) if meta.file_type().is_symlink() => Ok(Entry::Link),
        Ok(meta) if meta.is_file() => Ok(Entry::File {
            read_only: meta.permissions().readonly(),
        }),
        Ok(_) => Ok(Entry::Other),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Entry::Nothing),
        Err(error) => Err(ConfineError::from_io(error)),
    }
}

/// Write `bytes` to `name` in `folder` through a temporary file: renamed over
/// the name, or with `new` hard-linked in without replacing. The held folder
/// cannot be moved, so there is no moved-folder check here.
pub(crate) fn write(
    _root: &Root,
    folder: &Folder,
    _path: &Path,
    name: &OsStr,
    bytes: &[u8],
    new: bool,
) -> Result<Written, Unwritten> {
    let target = folder.path.join(name);
    let mut notes = Vec::new();
    let dacl = if new {
        None
    } else {
        replaced_dacl(folder, &target)?
    };
    let temp = write_temp(folder, name, bytes, dacl.as_ref(), &mut notes)?;
    before_land();
    let landed = if new {
        link_new(folder, temp.path(), &target, &mut notes)
    } else {
        std::fs::rename(temp.path(), &target).map_err(ConfineError::from_io)
    };
    // A replace renamed the temporary file away. A new name is a second link
    // to it, and a failed write leaves it: either way it goes.
    if landed.is_ok() && !new {
        temp.landed();
    } else if let Err(error) = temp.remove() {
        notes.push(error);
    }
    match landed {
        // A new file takes its folder's inherited DACL, which needs no copy.
        Ok(()) => Ok(Written {
            notes,
            warnings: Vec::new(),
        }),
        Err(cause) => Err(Unwritten { cause, notes }),
    }
}

/// The DACL of the regular file at `target` that a replace keeps, `None`
/// when nothing is there. A link swapped in at the name since the check is
/// refused; a DACL that cannot be read fails the write.
fn replaced_dacl(folder: &Folder, target: &Path) -> Result<Option<Dacl>, ConfineError> {
    let opened = OpenOptions::new()
        .access_mode(READ_CONTROL)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(OPEN_REPARSE_POINT)
        .open(target);
    let replaced = match opened {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(ConfineError::PermissionsNotKept(error)),
    };
    let (attributes, tag) = attribute_tag(&replaced).map_err(ConfineError::from_io)?;
    if attributes & FILE_ATTRIBUTE_DIRECTORY != 0 || reparse_is_a_link(attributes, tag) {
        return Err(ConfineError::Link);
    }
    require_in(folder, &replaced)?;
    Dacl::of(&replaced)
        .map(Some)
        .map_err(ConfineError::PermissionsNotKept)
}

fn write_temp(
    folder: &Folder,
    name: &OsStr,
    bytes: &[u8],
    dacl: Option<&Dacl>,
    notes: &mut Vec<io::Error>,
) -> Result<Temp, Unwritten> {
    let (mut file, temp) = create_temp(folder, name)?;
    temp_created();
    // Before anything is written to it: it must lie in the held folder, and
    // carry the replaced file's DACL.
    let written = require_in(folder, &file)
        .and_then(|()| match dacl {
            Some(dacl) => permission_copy_fault()
                .and_then(|()| dacl.apply(&file))
                .map_err(ConfineError::PermissionsNotKept),
            None => Ok(()),
        })
        .and_then(|()| {
            file.write_all(bytes)
                .and_then(|()| file.sync_all())
                .map_err(ConfineError::from_io)
        });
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

/// Hard-link `temp` in as `target` without replacing anything there; where
/// the volume has no hard links, claim the name with an exclusive create and
/// rename over the claim.
fn link_new(
    folder: &Folder,
    temp: &Path,
    target: &Path,
    notes: &mut Vec<io::Error>,
) -> Result<(), ConfineError> {
    let error = match std::fs::hard_link(temp, target) {
        Ok(()) => return Ok(()),
        Err(error) => error,
    };
    if !error.raw_os_error().is_some_and(makes_no_hard_links) {
        return Err(ConfineError::from_io(error));
    }
    let claim = OpenOptions::new()
        .write(true)
        .create_new(true)
        .custom_flags(OPEN_REPARSE_POINT)
        .open(target)
        .map_err(ConfineError::from_io)?;
    let landed = require_in(folder, &claim).and_then(|()| {
        drop(claim);
        std::fs::rename(temp, target).map_err(ConfineError::from_io)
    });
    if landed.is_err()
        && let Err(error) = std::fs::remove_file(target)
    {
        notes.push(error);
    }
    landed
}

/// A temporary file in a held folder, removed when dropped unless it landed
/// or was removed: a write that returns early or unwinds leaves none behind.
struct Temp {
    path: PathBuf,
    armed: bool,
}

impl Temp {
    fn path(&self) -> &Path {
        &self.path
    }

    /// It was renamed over its target: nothing is left to remove.
    fn landed(mut self) {
        self.armed = false;
    }

    /// Remove it now, the failure for the caller to note.
    fn remove(mut self) -> io::Result<()> {
        self.armed = false;
        std::fs::remove_file(&self.path)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        if self.armed {
            // Best effort on an early return or an unwind: there is no
            // caller left to note a failure to.
            let _removed = std::fs::remove_file(&self.path);
        }
    }
}

fn create_temp(folder: &Folder, name: &OsStr) -> Result<(File, Temp), ConfineError> {
    for _ in 0..TEMP_ATTEMPTS {
        let temp = folder.path.join(temp_name(name));
        // No sharing: nobody else can open the temporary file while it gets
        // its DACL and its bytes; it is closed only once both are in.
        let opened = OpenOptions::new()
            .write(true)
            .access_mode(GENERIC_WRITE | WRITE_DAC)
            .share_mode(FILE_SHARE_NONE)
            .create_new(true)
            .custom_flags(OPEN_REPARSE_POINT)
            .open(&temp);
        match opened {
            Ok(file) => {
                let temp = Temp {
                    path: temp,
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

/// Refuse `file` unless the system resolves it to a path in `folder` as it
/// was resolved when the folder was opened.
fn require_in(folder: &Folder, file: &File) -> Result<(), ConfineError> {
    let resolved = final_path(file).map_err(ConfineError::from_io)?;
    if resolved.starts_with(&folder.resolved) {
        Ok(())
    } else {
        Err(ConfineError::Link)
    }
}
