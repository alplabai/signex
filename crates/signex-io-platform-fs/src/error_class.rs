//! Which class a platform error code falls in, before its portable kind:
//! transient (`Busy`, `Unavailable`), a missing permission, a read-only
//! medium, a name the volume cannot hold, a link loop. Pure tables, so the
//! Windows one is tested on every platform.

/// The class of a platform error code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Class {
    Busy,
    Unavailable,
    Permission,
    ReadOnly,
    BadName,
    Loop,
    Other,
}

impl Class {
    /// The class of this platform's error `code`.
    pub(crate) fn of(code: i32) -> Self {
        #[cfg(windows)]
        return windows(code);
        #[cfg(unix)]
        return unix(code);
    }
}

/// A Windows error code's class.
#[cfg(any(windows, test))]
pub(crate) fn windows(code: i32) -> Class {
    match code {
        // ERROR_ACCESS_DENIED, ERROR_CLOUD_FILE_ACCESS_DENIED.
        5 | 395 => Class::Permission,
        // ERROR_WRITE_PROTECT, ERROR_CLOUD_FILE_READ_ONLY_VOLUME.
        19 | 381 => Class::ReadOnly,
        // ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION.
        32 | 33 => Class::Busy,
        // ERROR_INVALID_NAME.
        123 => Class::BadName,
        // ERROR_CANT_RESOLVE_FILENAME: too many links to follow.
        1921 => Class::Loop,
        // ERROR_REM_NOT_LIST, ERROR_BAD_NETPATH, ERROR_NETWORK_BUSY,
        // ERROR_DEV_NOT_EXIST, ERROR_UNEXP_NET_ERR, ERROR_NETNAME_DELETED,
        // ERROR_BAD_NET_NAME, ERROR_NETWORK_UNREACHABLE,
        // ERROR_HOST_UNREACHABLE, and the ERROR_CLOUD_FILE_* codes.
        51 | 53 | 54 | 55 | 59 | 64 | 67 | 1231 | 1232 => Class::Unavailable,
        code if is_cloud_file(code) => Class::Unavailable,
        _ => Class::Other,
    }
}

/// The `ERROR_CLOUD_FILE_*` codes (Windows SDK, `winerror.h`).
#[cfg(any(windows, test))]
fn is_cloud_file(code: i32) -> bool {
    const CLOUD_FILE: &[i32] = &[
        358, 362, 363, 364, 365, 366, 374, 375, 377, 378, 379, 380, 381, 382, 383, 386, 387, 388,
        389, 390, 391, 392, 393, 394, 395, 396, 397, 398, 404, 426, 434, 475,
    ];
    CLOUD_FILE.contains(&code)
}

/// A Unix `errno`'s class.
#[cfg(unix)]
pub(crate) fn unix(code: i32) -> Class {
    match code {
        libc::EACCES | libc::EPERM => Class::Permission,
        libc::EROFS => Class::ReadOnly,
        libc::EBUSY | libc::ETXTBSY => Class::Busy,
        libc::ENETDOWN
        | libc::ENETUNREACH
        | libc::ENETRESET
        | libc::EHOSTDOWN
        | libc::EHOSTUNREACH
        | libc::ESTALE
        | libc::ENOTCONN => Class::Unavailable,
        libc::ELOOP => Class::Loop,
        libc::ENAMETOOLONG => Class::BadName,
        _ => Class::Other,
    }
}
