//! What the system says about an opened file or folder handle: the one set
//! of low-level calls the confined notebook file access
//! (`document_ids::confined_fs`, #3443) and the agent journals
//! (`agent/journal/safe_fs.rs`) both decide on.
//!
//! FROZEN (decided 2026-12-17, Hakan): `signex-io-platform-fs` holds the
//! same calls. This copy is never widened in place: no new callers
//! (`scripts/check_confine_freeze.sh`); it is retired by moving its callers
//! behind ports, and deleted when the last one moves. See
//! `docs/architecture/confine-freeze.md`.

/// `openat` relative to the folder handle `dir`, with `mode` for a file it
/// creates.
#[cfg(unix)]
pub(crate) fn openat(
    dir: &std::fs::File,
    name: &std::ffi::CStr,
    flags: libc::c_int,
    mode: libc::c_uint,
) -> std::io::Result<std::fs::File> {
    use std::os::fd::{AsRawFd as _, FromRawFd as _};
    // SAFETY: `dir` is an open folder handle, `name` is a valid
    // NUL-terminated name that outlives the call, and the mode is passed as
    // the unsigned int `openat` reads.
    let fd = unsafe { libc::openat(dir.as_raw_fd(), name.as_ptr(), flags, mode) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: `fd` was just returned by `openat` and is owned by nothing else.
    Ok(unsafe { std::fs::File::from_raw_fd(fd) })
}

/// Whether a handle opened as itself (`FILE_FLAG_OPEN_REPARSE_POINT`) with
/// `attributes` and reparse `tag` is a link: a reparse point whose tag is a
/// name surrogate (a symbolic link, a junction). A cloud-file placeholder or
/// a deduplicated file is a reparse point too, but not a link.
#[cfg(any(windows, test))]
pub(crate) fn reparse_is_a_link(attributes: u32, tag: u32) -> bool {
    /// `FILE_ATTRIBUTE_REPARSE_POINT`.
    const REPARSE_POINT: u32 = 0x400;
    /// The name-surrogate bit of a reparse tag (`IsReparseTagNameSurrogate`).
    const NAME_SURROGATE: u32 = 0x2000_0000;
    attributes & REPARSE_POINT != 0 && tag & NAME_SURROGATE != 0
}

#[cfg(windows)]
pub(crate) mod windows {
    use std::fs::File;
    use std::io;
    use std::os::windows::io::AsRawHandle as _;
    use std::path::PathBuf;

    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_TAG_INFO, FileAttributeTagInfo,
        GetFileInformationByHandle, GetFileInformationByHandleEx, GetFinalPathNameByHandleW,
    };

    /// `FILE_FLAG_OPEN_REPARSE_POINT`: open a link itself, not what it points at.
    pub(crate) const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    /// `FILE_FLAG_BACKUP_SEMANTICS`: needed to open a folder.
    pub(crate) const BACKUP_SEMANTICS: u32 = 0x0200_0000;
    /// Share modes: read and write, never delete.
    pub(crate) const FILE_SHARE_READ: u32 = 0x1;
    pub(crate) const FILE_SHARE_WRITE: u32 = 0x2;
    /// File attributes of an opened handle.
    pub(crate) const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
    pub(crate) const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

    /// The path the system resolves `file` to.
    pub(crate) fn final_path(file: &File) -> io::Result<PathBuf> {
        use std::os::windows::ffi::OsStringExt as _;
        let handle = file.as_raw_handle() as HANDLE;
        let mut buffer = vec![0_u16; 1024];
        loop {
            // SAFETY: `handle` is open and `buffer` is writable for its length.
            let length = unsafe {
                GetFinalPathNameByHandleW(handle, buffer.as_mut_ptr(), buffer.len() as u32, 0)
            };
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

    /// What the system says about the opened handle itself.
    pub(crate) fn information(file: &File) -> io::Result<BY_HANDLE_FILE_INFORMATION> {
        // SAFETY: a zeroed information struct is a valid out-parameter.
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: the handle is open and `info` is writable.
        let done =
            unsafe { GetFileInformationByHandle(file.as_raw_handle() as HANDLE, &raw mut info) };
        if done == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(info)
        }
    }

    /// The attributes and the reparse tag of the opened handle itself.
    pub(crate) fn attribute_tag(file: &File) -> io::Result<(u32, u32)> {
        let mut info = FILE_ATTRIBUTE_TAG_INFO {
            FileAttributes: 0,
            ReparseTag: 0,
        };
        // SAFETY: the handle is open and `info` is writable for the size given.
        let done = unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle() as HANDLE,
                FileAttributeTagInfo,
                (&raw mut info).cast(),
                std::mem::size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32,
            )
        };
        if done == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok((info.FileAttributes, info.ReparseTag))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::reparse_is_a_link;

    /// Reparse tags as the system defines them.
    const SYMLINK: u32 = 0xA000_000C;
    const MOUNT_POINT: u32 = 0xA000_0003;
    const CLOUD_6: u32 = 0x9000_601A;
    const DEDUP: u32 = 0x8000_0013;
    const REPARSE_POINT: u32 = 0x400;

    /// A confined read refuses a symbolic link or a junction, and reads a
    /// OneDrive placeholder or a deduplicated file (#3443 review).
    #[test]
    fn only_a_name_surrogate_reparse_point_is_a_link() {
        assert!(reparse_is_a_link(REPARSE_POINT, SYMLINK));
        assert!(reparse_is_a_link(REPARSE_POINT, MOUNT_POINT));
        assert!(!reparse_is_a_link(REPARSE_POINT, CLOUD_6));
        assert!(!reparse_is_a_link(REPARSE_POINT, DEDUP));
        // Not a reparse point: the tag is not looked at.
        assert!(!reparse_is_a_link(0x20, SYMLINK));
    }
}
