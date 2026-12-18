//! What Windows says about an opened file or folder handle.

use std::fs::File;
use std::io;
use std::os::windows::io::AsRawHandle as _;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_TAG_INFO, FILE_DISPOSITION_INFO, FILE_ID_INFO,
    FILE_RENAME_INFO, FileAttributeTagInfo, FileDispositionInfo, FileIdInfo, FileRenameInfo,
    GetFileInformationByHandle, GetFileInformationByHandleEx, GetFinalPathNameByHandleW,
    GetVolumeInformationByHandleW, SetFileInformationByHandle,
};

/// Give the opened, verified `file` the name `to` (a full path; its folder
/// is held by the caller), replacing a file there only when `replace`
/// (`FileRenameInfo` on the handle, so the file renamed is the one checked,
/// whatever its old name now points at). The handle needs `DELETE` access.
/// Without `replace`, a file at `to` is `ERROR_ALREADY_EXISTS`.
pub(crate) fn rename_by_handle(file: &File, to: &Path, replace: bool) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt as _;
    let name: Vec<u16> = to.as_os_str().encode_wide().collect();
    let name_bytes = u32::try_from(name.len() * 2).map_err(io::Error::other)?;
    let offset = std::mem::offset_of!(FILE_RENAME_INFO, FileName);
    // The name runs past the struct's one-element array; u64 words keep the
    // buffer aligned for the struct, the trailing zero ends the name.
    let size = offset + name.len() * 2 + 2;
    let mut buffer = vec![0_u64; size.div_ceil(8)];
    let info: *mut FILE_RENAME_INFO = buffer.as_mut_ptr().cast();
    // SAFETY: `buffer` is zeroed, aligned for `FILE_RENAME_INFO` and large
    // enough for its fixed part and `name.len() + 1` UTF-16 units from
    // `FileName` on.
    unsafe {
        (*info).Anonymous.ReplaceIfExists = replace;
        (*info).RootDirectory = std::ptr::null_mut();
        (*info).FileNameLength = name_bytes;
        std::ptr::copy_nonoverlapping(
            name.as_ptr(),
            (&raw mut (*info).FileName).cast::<u16>(),
            name.len(),
        );
    }
    let bytes = u32::try_from(buffer.len() * 8).map_err(io::Error::other)?;
    // SAFETY: the handle is open and `buffer` holds a whole
    // `FILE_RENAME_INFO` of `bytes` bytes.
    let done = unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle() as HANDLE,
            FileRenameInfo,
            buffer.as_ptr().cast(),
            bytes,
        )
    };
    if done == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// Mark the opened `file` for deletion when its last handle closes
/// (`FileDispositionInfo` on the handle, so the file deleted is the one
/// created, whatever its name now points at). The handle needs `DELETE`
/// access.
pub(crate) fn delete_by_handle(file: &File) -> io::Result<()> {
    let info = FILE_DISPOSITION_INFO { DeleteFile: true };
    let size = size_of_u32::<FILE_DISPOSITION_INFO>()?;
    // SAFETY: the handle is open and `info` is readable for `size`.
    let done = unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle() as HANDLE,
            FileDispositionInfo,
            (&raw const info).cast(),
            size,
        )
    };
    if done == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// `FILE_FLAG_OPEN_REPARSE_POINT`: open a link itself, not what it points at.
pub(crate) const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
/// `FILE_FLAG_BACKUP_SEMANTICS`: needed to open a folder.
pub(crate) const BACKUP_SEMANTICS: u32 = 0x0200_0000;
/// Share modes. A write's held folder shares read and write, never delete;
/// the root is opened with delete sharing and never kept.
pub(crate) const FILE_SHARE_READ: u32 = 0x1;
pub(crate) const FILE_SHARE_WRITE: u32 = 0x2;
pub(crate) const FILE_SHARE_DELETE: u32 = 0x4;
/// Access rights: read a DACL, write one, and write the file's data.
pub(crate) const READ_CONTROL: u32 = 0x0002_0000;
pub(crate) const WRITE_DAC: u32 = 0x0004_0000;
pub(crate) const GENERIC_WRITE: u32 = 0x4000_0000;
/// Access right to rename or delete the file through its handle.
pub(crate) const DELETE: u32 = 0x0001_0000;
/// Access right enough to ask a handle what object it is.
pub(crate) const FILE_READ_ATTRIBUTES: u32 = 0x80;
/// No sharing: nobody else opens the file while this handle is open.
pub(crate) const FILE_SHARE_NONE: u32 = 0;
/// File attributes of an opened handle.
pub(crate) const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
pub(crate) const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

/// The path the system resolves `file` to.
pub(crate) fn final_path(file: &File) -> io::Result<PathBuf> {
    /// `VOLUME_NAME_DOS`.
    const DOS: u32 = 0;
    final_path_as(file, DOS)
}

/// The GUID path of the volume `file` lies on (`\\?\Volume{..}`), which a
/// cloned volume does not share even where it shares the serial.
pub(crate) fn volume_guid(file: &File) -> io::Result<String> {
    /// `VOLUME_NAME_GUID`.
    const GUID: u32 = 1;
    let path = final_path_as(file, GUID)?;
    crate::volume_of(&path.to_string_lossy())
        .map(str::to_owned)
        .ok_or_else(|| io::Error::other("the volume has no GUID path"))
}

fn final_path_as(file: &File, flags: u32) -> io::Result<PathBuf> {
    use std::os::windows::ffi::OsStringExt as _;
    let handle = file.as_raw_handle() as HANDLE;
    let mut buffer = vec![0_u16; 1024];
    loop {
        let capacity = u32::try_from(buffer.len()).map_err(io::Error::other)?;
        // SAFETY: `handle` is open and `buffer` is writable for `capacity`.
        let length =
            unsafe { GetFinalPathNameByHandleW(handle, buffer.as_mut_ptr(), capacity, flags) };
        if length == 0 {
            return Err(io::Error::last_os_error());
        }
        if length as usize > buffer.len() {
            buffer.resize(length as usize, 0);
            continue;
        }
        return Ok(PathBuf::from(std::ffi::OsString::from_wide(
            &buffer[..length as usize],
        )));
    }
}

/// The size of `T` as the Windows calls take it.
fn size_of_u32<T>() -> io::Result<u32> {
    u32::try_from(std::mem::size_of::<T>()).map_err(io::Error::other)
}

/// What the system says about the opened handle itself.
pub(crate) fn information(file: &File) -> io::Result<BY_HANDLE_FILE_INFORMATION> {
    // SAFETY: a zeroed information struct is a valid out-parameter.
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: the handle is open and `info` is writable.
    let done = unsafe { GetFileInformationByHandle(file.as_raw_handle() as HANDLE, &raw mut info) };
    if done == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(info)
    }
}

/// The volume serial and the 128-bit file id of the opened handle: what
/// the object is, exact on NTFS and `ReFS` alike.
pub(crate) fn file_id(file: &File) -> io::Result<(u64, [u8; 16])> {
    let mut info = FILE_ID_INFO::default();
    let size = size_of_u32::<FILE_ID_INFO>()?;
    // SAFETY: the handle is open and `info` is writable for `size`.
    let done = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle() as HANDLE,
            FileIdInfo,
            (&raw mut info).cast(),
            size,
        )
    };
    if done == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok((info.VolumeSerialNumber, info.FileId.Identifier))
    }
}

/// The file system flags of the volume the opened handle lies on.
pub(crate) fn volume_flags(file: &File) -> io::Result<u32> {
    let mut flags = 0_u32;
    // SAFETY: the handle is open, `flags` is writable, and every buffer
    // left out is null with a size of zero.
    let done = unsafe {
        GetVolumeInformationByHandleW(
            file.as_raw_handle() as HANDLE,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &raw mut flags,
            std::ptr::null_mut(),
            0,
        )
    };
    if done == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(flags)
    }
}

/// The attributes and the reparse tag of the opened handle itself.
pub(crate) fn attribute_tag(file: &File) -> io::Result<(u32, u32)> {
    let mut info = FILE_ATTRIBUTE_TAG_INFO {
        FileAttributes: 0,
        ReparseTag: 0,
    };
    let size = size_of_u32::<FILE_ATTRIBUTE_TAG_INFO>()?;
    // SAFETY: the handle is open and `info` is writable for `size`.
    let done = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle() as HANDLE,
            FileAttributeTagInfo,
            (&raw mut info).cast(),
            size,
        )
    };
    if done == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok((info.FileAttributes, info.ReparseTag))
    }
}
