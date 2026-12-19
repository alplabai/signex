//! The call every Unix step relative to a held folder handle goes through.

/// `openat` relative to the folder handle `dir`, with `mode` for a file it
/// creates.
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
