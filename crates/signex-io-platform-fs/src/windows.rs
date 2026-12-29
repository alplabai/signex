//! Windows: Windows has no `openat`, so every name below a folder is opened,
//! created and renamed relative to the held folder handle (`windows_nt`:
//! `NtCreateFile` and `NtSetInformationFile` with `RootDirectory`), one
//! plain name at a time and opened as itself. No path to a file or a child
//! folder is ever built from the caller's path: what a path now leads to
//! does not matter once the folder is held.
//!
//! The folder itself is opened by its resolved path and must resolve, from
//! the opened handle, to exactly that path inside the root; a folder swapped
//! for a link before the hold is refused. It is held without
//! `FILE_SHARE_DELETE`, so it and its ancestors cannot be renamed while it
//! is held. An empty held folder can still be turned into a junction in
//! place; since every name is then looked up relative to the held handle,
//! nothing is opened, created or renamed outside the root through it. A file
//! is opened as itself (a link is refused) and its own final path must lie in
//! the held folder; a write's temporary file is checked the same way before
//! anything is written to it.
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
//! The temporary file is created with no sharing, so no other process opens
//! it before its DACL and bytes are in. A replace keeps the access the
//! replaced file's DACL grants: it is copied to the temporary file before
//! any byte is written and read back, and a DACL that cannot be read or
//! copied, or does not come out granting the same access (`dacl_entries`),
//! refuses the replace (`ConfineError::PermissionsNotKept`) and leaves
//! the old file as it was; a default DACL is never used in its place.

use std::ffi::{OsStr, OsString};
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};

use windows_sys::Wdk::Storage::FileSystem::{
    FILE_CREATE, FILE_DIRECTORY_FILE, FILE_NON_DIRECTORY_FILE, FILE_OPEN, FILE_OPEN_IF,
};

use crate::files::WriteOpen;
use crate::root::{
    Entry, Landing, Parent, Root, TEMP_ATTEMPTS, TempName, Unwritten, Written, before_hold,
    before_land, before_reopen, permission_copy_fault, read_capped, temp_created,
};
use crate::windows_dacl::Dacl;
use crate::windows_handle::{
    BACKUP_SEMANTICS, DELETE, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_NONE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    GENERIC_WRITE, OPEN_REPARSE_POINT, READ_CONTROL, WRITE_DAC, attribute_tag, delete_by_handle,
    file_id, final_path, information, volume_flags, volume_guid,
};
use crate::windows_nt::{How, open_in, rename_in};
use crate::{ConfineError, RenameLanding};
use crate::{keeps_file_ids, opens_by_file_id, query_unsupported, reparse_is_a_link};

/// `FILE_GENERIC_READ`.
const GENERIC_READ_FILE: u32 = 0x0012_0089;
/// `FILE_GENERIC_WRITE` without `FILE_WRITE_DATA`: append only.
const APPEND_ONLY: u32 = 0x0012_0114;
/// `FILE_WRITE_DATA`: write at any offset, which a lock's record needs
/// (#4173).
const FILE_WRITE_DATA: u32 = 0x0002;
/// `FILE_LIST_DIRECTORY | FILE_TRAVERSE`, to hold a folder made here.
const FOLDER_ACCESS: u32 = 0x0001 | 0x0020;
/// `FILE_ATTRIBUTE_READONLY`.
const ATTRIBUTE_READONLY: u32 = 0x1;
/// `ERROR_DIRECTORY`: a file where a folder is asked for.
const NOT_A_FOLDER: i32 = 267;
/// Every share mode: a check of a name blocks nobody.
const SHARE_ALL: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;

/// An opened folder that was found inside the root, held while it is used.
/// Every name below it is reached through `held`, never through a path.
pub(crate) struct Folder {
    /// The folder's final path as the system resolved the held handle.
    resolved: PathBuf,
    held: File,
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
    let id = identity(&folder.held)?;
    Ok(Root { path, id })
}

/// The kind of the opened handle `file`: a link, a folder, or neither, with
/// its attributes.
fn kind_of(file: &File) -> Result<(u32, bool), ConfineError> {
    let (attributes, tag) = attribute_tag(file).map_err(ConfineError::from_io)?;
    Ok((attributes, reparse_is_a_link(attributes, tag)))
}

/// Make the folder `name` in `folder` (kept when it is there) relative to
/// the held handle, and hold it as itself: a link at the name is refused,
/// and its final path must lie in `folder`. The held folder cannot be
/// renamed while held, so there is no moved-folder check here (Unix needs
/// one).
pub(crate) fn create_folder(
    _root: &Root,
    folder: &Folder,
    _path: &Path,
    name: &OsStr,
) -> Result<Folder, ConfineError> {
    before_land();
    open_child(folder, name, FILE_OPEN_IF)
}

/// Make the folder `name` in `folder`: `true` when this call made it, `false`
/// when a folder (never a link) was there already.
pub(crate) fn make_folder(
    _root: &Root,
    folder: &Folder,
    _path: &Path,
    name: &OsStr,
) -> Result<bool, ConfineError> {
    before_land();
    match open_child(folder, name, FILE_CREATE) {
        Ok(_) => Ok(true),
        Err(ConfineError::AlreadyExists) => open_child(folder, name, FILE_OPEN).map(|_| false),
        Err(error) => Err(error),
    }
}

/// Remove the file `name` in `folder` when `is_same` says so of its bytes,
/// read and deleted through one handle that shares neither writing nor
/// deleting, so the file deleted is the file read.
pub(crate) fn remove_file_if(
    _root: &Root,
    folder: &Folder,
    _path: &Path,
    name: &OsStr,
    max_bytes: u64,
    is_same: impl FnOnce(&[u8]) -> bool,
) -> Result<bool, ConfineError> {
    let how = How {
        access: GENERIC_READ_FILE | DELETE,
        share: FILE_SHARE_READ,
        disposition: FILE_OPEN,
        options: FILE_NON_DIRECTORY_FILE,
        as_itself: true,
    };
    let file = open_in(&folder.held, name, how)
        .map_err(ConfineError::from_io)?
        .file;
    if kind_of(&file)?.1 {
        return Err(ConfineError::Link);
    }
    require_in(folder, &file)?;
    let read = file.try_clone().map_err(ConfineError::from_io)?;
    if !is_same(&read_capped(read, max_bytes)?) {
        return Ok(false);
    }
    delete_by_handle(&file)
        .map(|()| true)
        .map_err(ConfineError::from_io)
}

/// Remove the folder `name` in `folder` when it is empty.
pub(crate) fn remove_empty_folder(
    _root: &Root,
    folder: &Folder,
    _path: &Path,
    name: &OsStr,
) -> Result<bool, ConfineError> {
    let how = How {
        access: DELETE | FILE_READ_ATTRIBUTES,
        share: SHARE_ALL,
        disposition: FILE_OPEN,
        options: FILE_DIRECTORY_FILE,
        as_itself: true,
    };
    let held = open_in(&folder.held, name, how)
        .map_err(ConfineError::from_io)?
        .file;
    if kind_of(&held)?.1 {
        return Err(ConfineError::Link);
    }
    require_in(folder, &held)?;
    match delete_by_handle(&held) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::DirectoryNotEmpty => Ok(false),
        Err(error) => Err(ConfineError::from_io(error)),
    }
}

/// Open the folder `name` in the root, held as itself and never made:
/// nothing there is `NotFound`, a link `Link`, anything else `NotAFile`.
pub(crate) fn open_folder_in(root: &Root, name: &OsStr) -> Result<Folder, ConfineError> {
    open_child(&open_folder(root, &root.path)?, name, FILE_OPEN)
}

/// Open, or with `FILE_OPEN_IF` make, the folder `name` in `folder` and
/// hold it as itself (see [`create_folder`]).
fn open_child(folder: &Folder, name: &OsStr, disposition: u32) -> Result<Folder, ConfineError> {
    let how = How {
        access: FOLDER_ACCESS | FILE_READ_ATTRIBUTES,
        share: FILE_SHARE_READ | FILE_SHARE_WRITE,
        disposition,
        options: FILE_DIRECTORY_FILE,
        as_itself: true,
    };
    let held = match open_in(&folder.held, name, how) {
        Ok(opened) => opened.file,
        Err(error) if error.raw_os_error() == Some(NOT_A_FOLDER) => {
            return Err(ConfineError::NotAFile);
        }
        Err(error) => return Err(ConfineError::from_io(error)),
    };
    let (attributes, link) = kind_of(&held)?;
    if link {
        return Err(ConfineError::Link);
    }
    if attributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
        return Err(ConfineError::NotAFile);
    }
    let resolved = final_path(&held).map_err(ConfineError::from_io)?;
    if !resolved.starts_with(&folder.resolved) {
        return Err(ConfineError::Link);
    }
    Ok(Folder { resolved, held })
}

/// Open `name` in `folder` to write as `open` says, opened or created
/// relative to the held handle (the folder's inherited DACL for a new file),
/// never through a link or to a file with another link. The opened handle
/// is checked to lie in the folder; nothing is written or synced here. An
/// append shares the file for reading only; a lock's handle shares it with
/// every opener, so concurrent appends each open it.
pub(crate) fn open_to_write(
    _root: &Root,
    folder: &Folder,
    _path: &Path,
    name: &OsStr,
    open: WriteOpen,
) -> Result<File, ConfineError> {
    before_land();
    let (access, share) = match open {
        WriteOpen::Append => (APPEND_ONLY, FILE_SHARE_READ),
        WriteOpen::Lock => (GENERIC_READ_FILE | APPEND_ONLY | FILE_WRITE_DATA, SHARE_ALL),
    };
    let how = How {
        access: access | FILE_READ_ATTRIBUTES,
        share,
        disposition: FILE_OPEN_IF,
        options: FILE_NON_DIRECTORY_FILE,
        as_itself: true,
    };
    let itself = open_in(&folder.held, name, how)
        .map_err(|error| folder_is_not_a_file(folder, name, error))?
        .file;
    require_in(folder, &itself)?;
    let (attributes, link) = kind_of(&itself)?;
    if link {
        return Err(ConfineError::Link);
    }
    if attributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
        return Err(ConfineError::NotAFile);
    }
    // Another reparse point (a cloud-file placeholder) is opened again so the
    // system serves it, as `open_file` does: never created, and only the file
    // the first handle opened.
    let file = if attributes & FILE_ATTRIBUTE_REPARSE_POINT == 0 {
        itself
    } else {
        reopen_same(itself, folder, name, how)?
    };
    require_in(folder, &file)?;
    require_one_link(&file)?;
    Ok(file)
}

/// Open `name` in `folder` again relative to the held handle, following a
/// non-link reparse point and never creating, once `first` is closed, and
/// refuse what opens unless it is the file `first` was (same volume serial
/// and file id).
pub(crate) fn reopen_same(
    first: File,
    folder: &Folder,
    name: &OsStr,
    how: How,
) -> Result<File, ConfineError> {
    let was = file_id(&first).map_err(ConfineError::from_io)?;
    drop(first);
    before_reopen();
    let again = open_in(
        &folder.held,
        name,
        How {
            disposition: FILE_OPEN,
            as_itself: false,
            ..how
        },
    )
    .map_err(ConfineError::from_io)?
    .file;
    if file_id(&again).map_err(ConfineError::from_io)? == was {
        Ok(again)
    } else {
        Err(ConfineError::Link)
    }
}

/// Refuse a file with more than one name: a hard link can name a file kept
/// outside the root.
pub(crate) fn require_one_link(file: &File) -> Result<(), ConfineError> {
    let links = information(file)
        .map_err(ConfineError::from_io)?
        .nNumberOfLinks;
    if links == 1 {
        Ok(())
    } else {
        Err(ConfineError::Link)
    }
}

/// The name a file at `name` in `folder` really has (its long name when
/// `name` is a short 8.3 alias), `None` when nothing is there. A rename or
/// a replace lands under it, so a save through a short name keeps the long
/// one.
fn real_name(folder: &Folder, name: &OsStr) -> Result<Option<OsString>, ConfineError> {
    let how = How {
        access: FILE_READ_ATTRIBUTES,
        share: SHARE_ALL,
        disposition: FILE_OPEN,
        options: 0,
        as_itself: true,
    };
    match open_in(&folder.held, name, how) {
        Ok(opened) => {
            let resolved = final_path(&opened.file).map_err(ConfineError::from_io)?;
            Ok(resolved.file_name().map(OsStr::to_os_string))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(ConfineError::from_io(error)),
    }
}

/// Rename `from`'s name to `to`'s, both relative to their held folders,
/// which cannot be moved under the rename (no moved-folder check needed,
/// unlike Unix). The source is opened as itself, never created, and
/// verified (not a link or a folder, inside its held folder) before the
/// rename is made on that handle into the held target folder.
pub(crate) fn rename(
    _root: &Root,
    from: &Parent<'_>,
    to: &Parent<'_>,
    landing: RenameLanding,
) -> Result<Written, ConfineError> {
    let how = How {
        access: DELETE | FILE_READ_ATTRIBUTES,
        share: SHARE_ALL,
        disposition: FILE_OPEN,
        options: 0,
        as_itself: true,
    };
    let source = open_in(&from.held.held, from.name, how)
        .map_err(ConfineError::from_io)?
        .file;
    let (attributes, link) = kind_of(&source)?;
    if link {
        return Err(ConfineError::Link);
    }
    if attributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
        return Err(ConfineError::NotAFile);
    }
    require_in(&from.held, &source)?;
    let replace = landing == RenameLanding::Replace;
    let name = match real_name(&to.held, to.name)? {
        Some(real) if replace => real,
        _ => to.name.to_os_string(),
    };
    rename_in(&source, &to.held.held, &name, replace).map_err(ConfineError::from_io)?;
    Ok(Written::default())
}

/// Open the root folder at `path` (already resolved), with delete sharing,
/// to take its identity; the handle is not kept.
pub(crate) fn open_root(path: &Path) -> Result<File, ConfineError> {
    let held = OpenOptions::new()
        .read(true)
        .share_mode(SHARE_ALL)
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
        .share_mode(SHARE_ALL)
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

/// Open and hold `folder` (already resolved, links followed) and refuse it
/// unless the bound root is still where it was opened and the folder opened
/// resolves to exactly `folder`, inside the root: a folder swapped for a
/// link (even one into the root) between the resolution and the hold is
/// refused (`Link`). The root is checked again once the folder is held: from
/// then on, for this operation, no ancestor of the folder can be renamed, so
/// a root swapped between the first check and the hold is caught.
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
    if resolved != folder {
        return Err(ConfineError::Link);
    }
    Ok(Folder { resolved, held })
}

/// Open `name` in `folder` to read, relative to the held handle, never
/// through a link. Only a name surrogate (a symbolic link, a junction) is a
/// link: another reparse point (a cloud-file placeholder, a deduplicated
/// file) is opened again so the system serves its bytes; that second open
/// must find the same file, and the final-path check on it decides.
pub(crate) fn open_file(folder: &Folder, name: &OsStr) -> Result<File, ConfineError> {
    let how = How {
        access: GENERIC_READ_FILE,
        share: SHARE_ALL,
        disposition: FILE_OPEN,
        options: 0,
        as_itself: true,
    };
    let itself = open_in(&folder.held, name, how)
        .map_err(ConfineError::from_io)?
        .file;
    let (attributes, link) = kind_of(&itself)?;
    if link {
        return Err(ConfineError::Link);
    }
    if attributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
        return Err(ConfineError::NotAFile);
    }
    let file = if attributes & FILE_ATTRIBUTE_REPARSE_POINT == 0 {
        itself
    } else {
        reopen_same(itself, folder, name, how)?
    };
    require_in(folder, &file)?;
    Ok(file)
}

/// An append open refused because a folder is at the name answers
/// `NotAFile`, a link there `Link`, as on Unix. Any other failure keeps its
/// own kind.
fn folder_is_not_a_file(folder: &Folder, name: &OsStr, error: io::Error) -> ConfineError {
    match entry(folder, name) {
        Ok(Entry::Link) => ConfineError::Link,
        Ok(Entry::Other) => ConfineError::NotAFile,
        _ => ConfineError::from_io(error),
    }
}

/// What is at `name` in `folder`, the link itself if it is one, read from a
/// handle opened relative to the held folder.
pub(crate) fn entry(folder: &Folder, name: &OsStr) -> Result<Entry, ConfineError> {
    let how = How {
        access: FILE_READ_ATTRIBUTES,
        share: SHARE_ALL,
        disposition: FILE_OPEN,
        options: 0,
        as_itself: true,
    };
    let opened = match open_in(&folder.held, name, how) {
        Ok(opened) => opened.file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Entry::Nothing),
        Err(error) => return Err(ConfineError::from_io(error)),
    };
    let (attributes, link) = kind_of(&opened)?;
    Ok(if link {
        Entry::Link
    } else if attributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
        Entry::Other
    } else {
        Entry::File {
            read_only: attributes & ATTRIBUTE_READONLY != 0,
        }
    })
}

/// Write `bytes` to `name` in `folder` through a temporary file created
/// relative to the held handle, landed by a rename on its own verified
/// handle into the held folder: over the name (its long name, when `name` is
/// a short alias), or with `new` only where nothing is (the rename refuses
/// to replace, so a reader never sees the name empty or partial). The held
/// folder cannot be moved, so there is no moved-folder check here.
pub(crate) fn write(
    _root: &Root,
    folder: &Folder,
    _path: &Path,
    name: &OsStr,
    bytes: &mut dyn io::Read,
    landing: Landing,
    temp_named: TempName<'_>,
) -> Result<Written, Unwritten> {
    let new = landing == Landing::New;
    let mut notes = Vec::new();
    let (dacl, target) = if new {
        (None, name.to_os_string())
    } else {
        match replaced(folder, name)? {
            Some((dacl, real)) => (Some(dacl), real),
            None => (None, name.to_os_string()),
        }
    };
    let temp = write_temp(folder, (name, temp_named), bytes, dacl.as_ref(), &mut notes)?;
    before_land();
    let landed = rename_in(temp.file(), &folder.held, &target, !new).map_err(ConfineError::from_io);
    // Landed, the temporary file is the target; else it goes.
    if landed.is_ok() {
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

/// The DACL of the regular file at `name` that a replace keeps, and the
/// file's real name, `None` when nothing is there. A link swapped in at the
/// name since the check is refused; a DACL that cannot be read fails the
/// write.
fn replaced(folder: &Folder, name: &OsStr) -> Result<Option<(Dacl, OsString)>, ConfineError> {
    let how = How {
        access: READ_CONTROL | FILE_READ_ATTRIBUTES,
        share: SHARE_ALL,
        disposition: FILE_OPEN,
        options: 0,
        as_itself: true,
    };
    let file = match open_in(&folder.held, name, how) {
        Ok(opened) => opened.file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(ConfineError::PermissionsNotKept(error)),
    };
    let (attributes, link) = kind_of(&file)?;
    if attributes & FILE_ATTRIBUTE_DIRECTORY != 0 || link {
        return Err(ConfineError::Link);
    }
    require_in(folder, &file)?;
    let resolved = final_path(&file).map_err(ConfineError::from_io)?;
    let real = resolved
        .file_name()
        .map_or_else(|| name.to_os_string(), OsStr::to_os_string);
    let dacl = Dacl::of(&file).map_err(ConfineError::PermissionsNotKept)?;
    Ok(Some((dacl, real)))
}

fn write_temp(
    folder: &Folder,
    (name, temp_named): (&OsStr, TempName<'_>),
    bytes: &mut dyn io::Read,
    dacl: Option<&Dacl>,
    notes: &mut Vec<io::Error>,
) -> Result<Temp, Unwritten> {
    let temp = create_temp(folder, name, temp_named)?;
    temp_created();
    let mut file = temp.file();
    // Before anything is written to it: it must lie in the held folder, and
    // carry the replaced file's DACL, exactly. The handle stays open,
    // unshared, until it lands or is removed.
    let written = require_in(folder, file)
        .and_then(|()| match dacl {
            Some(dacl) => permission_copy_fault()
                .and_then(|()| dacl.apply(file))
                .map_err(ConfineError::PermissionsNotKept),
            None => Ok(()),
        })
        .and_then(|()| {
            io::copy(bytes, &mut file)
                .and_then(|_| file.sync_all())
                .map_err(ConfineError::from_io)
        });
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

/// A temporary file's own handle (unshared, with `DELETE` access): it lands
/// by a rename on this handle, and is otherwise deleted through it when
/// dropped, so a write that returns early or unwinds leaves none behind and
/// never deletes by name.
struct Temp {
    file: File,
    armed: bool,
}

impl Temp {
    fn file(&self) -> &File {
        &self.file
    }

    /// It was renamed over its target: the handle closes, nothing to remove.
    fn landed(mut self) {
        self.armed = false;
    }

    /// Delete it now through its handle, the failure for the caller to note.
    fn remove(mut self) -> io::Result<()> {
        self.armed = false;
        delete_by_handle(&self.file)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        if self.armed {
            // Best effort on an early return or an unwind: there is no
            // caller left to note a failure to.
            let _deleted = delete_by_handle(&self.file);
        }
    }
}

/// A new, empty temporary file for `name`, created relative to the held
/// handle under a fresh name, never replacing anything there.
fn create_temp(
    folder: &Folder,
    name: &OsStr,
    temp_named: TempName<'_>,
) -> Result<Temp, ConfineError> {
    // No sharing: nobody else can open the temporary file while it gets
    // its DACL and its bytes, or until it lands or is deleted through this
    // handle (`DELETE` access for both).
    let how = How {
        access: GENERIC_WRITE | WRITE_DAC | READ_CONTROL | DELETE,
        share: FILE_SHARE_NONE,
        disposition: FILE_CREATE,
        options: FILE_NON_DIRECTORY_FILE,
        as_itself: true,
    };
    for _ in 0..TEMP_ATTEMPTS {
        match open_in(&folder.held, &temp_named.for_target(name), how) {
            Ok(opened) => {
                return Ok(Temp {
                    file: opened.file,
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
