//! Windows: open, create and rename one name relative to a held folder
//! handle (`NtCreateFile` and `NtSetInformationFile` with `RootDirectory`),
//! so the name is looked up in the folder the handle holds, whatever any
//! path to it now leads to. The name is always one plain component, and is
//! opened as itself (`FILE_OPEN_REPARSE_POINT`): a link at it is never
//! followed, and the caller checks the opened handle.

use std::ffi::OsStr;
use std::fs::File;
use std::io;
use std::os::windows::ffi::OsStrExt as _;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _};

use windows_sys::Wdk::Foundation::OBJECT_ATTRIBUTES;
use windows_sys::Wdk::Storage::FileSystem::{
    FILE_OPEN_REPARSE_POINT, FILE_RENAME_INFORMATION, FILE_RENAME_POSIX_SEMANTICS,
    FILE_RENAME_REPLACE_IF_EXISTS, FILE_SYNCHRONOUS_IO_NONALERT, FileRenameInformation,
    FileRenameInformationEx, NtCreateFile, NtSetInformationFile,
};
use windows_sys::Win32::Foundation::{
    HANDLE, OBJ_CASE_INSENSITIVE, RtlNtStatusToDosError, STATUS_DELETE_PENDING, UNICODE_STRING,
};
use windows_sys::Win32::System::IO::IO_STATUS_BLOCK;

/// `SYNCHRONIZE`: needed with `FILE_SYNCHRONOUS_IO_NONALERT`.
const SYNCHRONIZE: u32 = 0x0010_0000;
/// `FILE_ATTRIBUTE_NORMAL`, for a file this call creates.
const ATTRIBUTE_NORMAL: u32 = 0x80;
/// `ERROR_INVALID_NAME`: a name that is not one plain component.
const INVALID_NAME: i32 = 123;

/// How [`open_in`] opens the name.
#[derive(Clone, Copy)]
pub(crate) struct How {
    pub(crate) access: u32,
    pub(crate) share: u32,
    /// `FILE_OPEN`, `FILE_CREATE` or `FILE_OPEN_IF`.
    pub(crate) disposition: u32,
    /// `FILE_DIRECTORY_FILE`, `FILE_NON_DIRECTORY_FILE` or 0.
    pub(crate) options: u32,
    /// Open a reparse point as itself (the default); `false` only to reopen
    /// a non-link reparse point (a cloud-file placeholder) the caller has
    /// already opened as itself, so the system serves its bytes.
    pub(crate) as_itself: bool,
}

/// An opened name.
pub(crate) struct Opened {
    pub(crate) file: File,
}

/// The name as UTF-16, refused unless it is one plain component.
fn plain_name(name: &OsStr) -> io::Result<Vec<u16>> {
    let wide: Vec<u16> = name.encode_wide().collect();
    let separator = |unit: &u16| *unit == u16::from(b'\\') || *unit == u16::from(b'/');
    let dots = name == "." || name == "..";
    if wide.is_empty() || wide.iter().any(separator) || dots {
        return Err(io::Error::from_raw_os_error(INVALID_NAME));
    }
    Ok(wide)
}

/// The Win32 error of a failed NT call. A file being deleted
/// (`STATUS_DELETE_PENDING`, which the system's conversion turns into
/// "access is denied") keeps its own code, `ERROR_DELETE_PENDING`, so a read
/// can tell a rotation's replaced file from a real refusal (#4264); both are
/// a missing permission to the callers.
fn nt_error(status: i32) -> io::Error {
    if status == STATUS_DELETE_PENDING {
        return io::Error::from_raw_os_error(crate::error_class::win::ERROR_DELETE_PENDING);
    }
    // SAFETY: a plain conversion of a status code.
    let code = unsafe { RtlNtStatusToDosError(status) };
    io::Error::from_raw_os_error(i32::try_from(code).unwrap_or(i32::MAX))
}

#[cfg(all(test, windows))]
mod nt_error_tests {
    use super::*;
    use crate::ConfineError;

    /// #4264: a file being deleted keeps `ERROR_DELETE_PENDING` and is still
    /// a missing permission; access denied stays 5.
    #[test]
    fn a_file_being_deleted_keeps_its_own_code_and_is_a_missing_permission() {
        let pending = nt_error(STATUS_DELETE_PENDING);
        assert_eq!(pending.raw_os_error(), Some(303));
        assert!(matches!(
            ConfineError::from_io(pending),
            ConfineError::PermissionNeeded(_)
        ));
        let denied = nt_error(windows_sys::Win32::Foundation::STATUS_ACCESS_DENIED);
        assert_eq!(denied.raw_os_error(), Some(5));
    }
}

/// Open (or create, as `how` says) `name` in the folder `dir` holds,
/// relative to that handle.
pub(crate) fn open_in(dir: &File, name: &OsStr, how: How) -> io::Result<Opened> {
    let mut wide = plain_name(name)?;
    let length = u16::try_from(wide.len() * 2).map_err(io::Error::other)?;
    let object_name = UNICODE_STRING {
        Length: length,
        MaximumLength: length,
        Buffer: wide.as_mut_ptr(),
    };
    let attributes = OBJECT_ATTRIBUTES {
        Length: u32::try_from(std::mem::size_of::<OBJECT_ATTRIBUTES>())
            .map_err(io::Error::other)?,
        RootDirectory: dir.as_raw_handle() as HANDLE,
        ObjectName: &raw const object_name,
        Attributes: OBJ_CASE_INSENSITIVE,
        SecurityDescriptor: std::ptr::null(),
        SecurityQualityOfService: std::ptr::null(),
    };
    let mut options = how.options | FILE_SYNCHRONOUS_IO_NONALERT;
    if how.as_itself {
        options |= FILE_OPEN_REPARSE_POINT;
    }
    let mut handle: HANDLE = std::ptr::null_mut();
    let mut status_block = IO_STATUS_BLOCK::default();
    // SAFETY: every pointer is valid for the call: `attributes` points at
    // `object_name`, whose buffer `wide` outlives the call, and `handle` and
    // `status_block` are writable.
    let status = unsafe {
        NtCreateFile(
            &raw mut handle,
            how.access | SYNCHRONIZE,
            &raw const attributes,
            &raw mut status_block,
            std::ptr::null(),
            ATTRIBUTE_NORMAL,
            how.share,
            how.disposition,
            options,
            std::ptr::null(),
            0,
        )
    };
    if status < 0 {
        return Err(nt_error(status));
    }
    // SAFETY: `handle` was just opened by `NtCreateFile` and is owned by
    // nothing else.
    let file = unsafe { File::from_raw_handle(handle.cast()) };
    Ok(Opened { file })
}

/// Give the opened `file` the name `name` in the folder `dir` holds,
/// relative to that handle, replacing a file there only when `replace`.
/// The handle needs `DELETE` access. Without `replace`, a file at the name
/// is `ERROR_ALREADY_EXISTS`.
///
/// A replace uses POSIX semantics where the file system has them, so a
/// file at the name that a reader holds open (sharing delete) is still
/// replaced, as on Unix; elsewhere (FAT, an older system) the plain replace.
pub(crate) fn rename_in(file: &File, dir: &File, name: &OsStr, replace: bool) -> io::Result<()> {
    let wide = plain_name(name)?;
    if !replace {
        return set_name(file, dir, &wide, Rename::Plain { replace: false });
    }
    let posix = FILE_RENAME_REPLACE_IF_EXISTS | FILE_RENAME_POSIX_SEMANTICS;
    match set_name(file, dir, &wide, Rename::Ex { flags: posix }) {
        Err(error) if no_posix_rename(&error) => {
            set_name(file, dir, &wide, Rename::Plain { replace: true })
        }
        renamed => renamed,
    }
}

/// `ERROR_INVALID_PARAMETER`, `ERROR_NOT_SUPPORTED` or
/// `ERROR_INVALID_FUNCTION`: no `FileRenameInformationEx` there.
fn no_posix_rename(error: &io::Error) -> bool {
    matches!(error.raw_os_error(), Some(87 | 50 | 1))
}

/// Which rename information class a rename sets.
#[derive(Clone, Copy)]
enum Rename {
    Plain { replace: bool },
    Ex { flags: u32 },
}

fn set_name(file: &File, dir: &File, wide: &[u16], how: Rename) -> io::Result<()> {
    let name_bytes = u32::try_from(wide.len() * 2).map_err(io::Error::other)?;
    let offset = std::mem::offset_of!(FILE_RENAME_INFORMATION, FileName);
    // The name runs past the struct's one-element array; u64 words keep the
    // buffer aligned for the struct.
    let size = offset + wide.len() * 2 + 2;
    let mut buffer = vec![0_u64; size.div_ceil(8)];
    let info: *mut FILE_RENAME_INFORMATION = buffer.as_mut_ptr().cast();
    // SAFETY: `buffer` is zeroed, aligned for `FILE_RENAME_INFORMATION` and
    // large enough for its fixed part and `wide.len() + 1` UTF-16 units from
    // `FileName` on.
    unsafe {
        match how {
            Rename::Plain { replace } => (*info).Anonymous.ReplaceIfExists = replace,
            Rename::Ex { flags } => (*info).Anonymous.Flags = flags,
        }
        (*info).RootDirectory = dir.as_raw_handle() as HANDLE;
        (*info).FileNameLength = name_bytes;
        std::ptr::copy_nonoverlapping(
            wide.as_ptr(),
            (&raw mut (*info).FileName).cast::<u16>(),
            wide.len(),
        );
    }
    let bytes = u32::try_from(buffer.len() * 8).map_err(io::Error::other)?;
    let mut status_block = IO_STATUS_BLOCK::default();
    // SAFETY: the handle is open and `buffer` holds a whole
    // `FILE_RENAME_INFORMATION` of `bytes` bytes.
    let status = unsafe {
        NtSetInformationFile(
            file.as_raw_handle() as HANDLE,
            &raw mut status_block,
            buffer.as_ptr().cast(),
            bytes,
            match how {
                Rename::Plain { .. } => FileRenameInformation,
                Rename::Ex { .. } => FileRenameInformationEx,
            },
        )
    };
    if status < 0 {
        Err(nt_error(status))
    } else {
        Ok(())
    }
}
