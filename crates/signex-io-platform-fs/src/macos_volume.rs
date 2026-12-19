//! macOS: whether the volume of a held root says its object ids persist
//! (`VOL_CAP_FMT_PERSISTENTOBJECTIDS`, read with `fgetattrlist` on the held
//! handle). The capability decides, never the file system's name: a volume
//! that does not say so, or that does not support the query, binds no root.

use std::fs::File;
use std::io;
use std::os::fd::AsRawFd as _;

use crate::ConfineError;

/// Refuse (`NoStableIdentity`) unless the volume `handle` lies on reports
/// persistent object ids, valid and set.
pub(crate) fn require_persistent_ids(handle: &File) -> Result<(), ConfineError> {
    decide(format_capabilities(handle))
}

/// What a capability answer means: persistent ids valid and set bind; a
/// volume without them, or one that does not support the query (`ENOTSUP`,
/// `EINVAL`), is `NoStableIdentity`; any other failure (`EIO`, `EINTR`, ..)
/// keeps its own kind and cause, as the Windows identity query does.
pub(crate) fn decide(answer: io::Result<(u32, u32)>) -> Result<(), ConfineError> {
    match answer {
        Ok((valid, set)) if crate::keeps_object_ids(valid, set) => Ok(()),
        Ok(_) => Err(ConfineError::NoStableIdentity),
        Err(error) if matches!(error.raw_os_error(), Some(libc::ENOTSUP | libc::EINVAL)) => {
            Err(ConfineError::NoStableIdentity)
        }
        Err(error) => Err(ConfineError::from_io(error)),
    }
}

/// The volume's format capabilities: which bits are valid, which are set.
fn format_capabilities(handle: &File) -> io::Result<(u32, u32)> {
    /// The reply `fgetattrlist` packs: its length, then the capabilities.
    #[repr(C)]
    struct Reply {
        length: u32,
        capabilities: libc::vol_capabilities_attr_t,
    }
    let mut list = libc::attrlist {
        bitmapcount: libc::ATTR_BIT_MAP_COUNT,
        reserved: 0,
        commonattr: 0,
        volattr: libc::ATTR_VOL_INFO | libc::ATTR_VOL_CAPABILITIES,
        dirattr: 0,
        fileattr: 0,
        forkattr: 0,
    };
    // SAFETY: a zeroed reply is a valid out-parameter.
    let mut reply: Reply = unsafe { std::mem::zeroed() };
    // SAFETY: the handle is open, `list` asks only for the volume
    // capabilities, and `reply` is writable for its size.
    let done = unsafe {
        libc::fgetattrlist(
            handle.as_raw_fd(),
            (&raw mut list).cast(),
            (&raw mut reply).cast(),
            std::mem::size_of::<Reply>(),
            0,
        )
    };
    if done != 0 {
        return Err(io::Error::last_os_error());
    }
    let format = libc::VOL_CAPABILITIES_FORMAT;
    Ok((
        reply.capabilities.valid[format],
        reply.capabilities.capabilities[format],
    ))
}
