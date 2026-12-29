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
    use win::*;
    match code {
        // A file being deleted is refused as access is (#4264): kept a
        // permission, so a refusal that lasts reads as before.
        ERROR_ACCESS_DENIED | ERROR_DELETE_PENDING | ERROR_CLOUD_FILE_ACCESS_DENIED => {
            Class::Permission
        }
        ERROR_WRITE_PROTECT | ERROR_CLOUD_FILE_READ_ONLY_VOLUME => Class::ReadOnly,
        ERROR_SHARING_VIOLATION
        | ERROR_LOCK_VIOLATION
        | ERROR_CLOUD_FILE_IN_USE
        | ERROR_CLOUD_FILE_PROPERTY_LOCK_CONFLICT => Class::Busy,
        ERROR_INVALID_NAME | ERROR_FILENAME_EXCED_RANGE => Class::BadName,
        ERROR_CANT_RESOLVE_FILENAME => Class::Loop,
        // The device, the network or a cloud file provider did not answer,
        // for now.
        ERROR_NOT_READY
        | ERROR_REM_NOT_LIST
        | ERROR_BAD_NETPATH
        | ERROR_NETWORK_BUSY
        | ERROR_DEV_NOT_EXIST
        | ERROR_UNEXP_NET_ERR
        | ERROR_NETNAME_DELETED
        | ERROR_BAD_NET_NAME
        | ERROR_NETWORK_UNREACHABLE
        | ERROR_HOST_UNREACHABLE
        | ERROR_CLOUD_FILE_PROVIDER_NOT_RUNNING
        | ERROR_CLOUD_FILE_INSUFFICIENT_RESOURCES
        | ERROR_CLOUD_FILE_NETWORK_UNAVAILABLE
        | ERROR_CLOUD_FILE_REQUEST_ABORTED
        | ERROR_CLOUD_FILE_REQUEST_CANCELED
        | ERROR_CLOUD_FILE_PROVIDER_TERMINATED
        | ERROR_CLOUD_FILE_REQUEST_TIMEOUT
        | ERROR_CLOUD_FILE_US_MESSAGE_TIMEOUT => Class::Unavailable,
        // The other cloud file codes (corruption, not supported, failed
        // validation, pinned, ..) are not transient: `Io`, with the cause.
        _ => Class::Other,
    }
}

/// The Windows error codes classified here, named as in the Windows SDK
/// (`winerror.h`); `windows_sys` is not built off Windows, so the Windows
/// test checks each value against it.
#[cfg(any(windows, test))]
#[allow(
    dead_code,
    reason = "the codes left to `Io` are named for the table test and the SDK check"
)]
pub(crate) mod win {
    pub(crate) const ERROR_ACCESS_DENIED: i32 = 5;
    pub(crate) const ERROR_WRITE_PROTECT: i32 = 19;
    pub(crate) const ERROR_NOT_READY: i32 = 21;
    pub(crate) const ERROR_SHARING_VIOLATION: i32 = 32;
    pub(crate) const ERROR_LOCK_VIOLATION: i32 = 33;
    pub(crate) const ERROR_REM_NOT_LIST: i32 = 51;
    pub(crate) const ERROR_BAD_NETPATH: i32 = 53;
    pub(crate) const ERROR_NETWORK_BUSY: i32 = 54;
    pub(crate) const ERROR_DEV_NOT_EXIST: i32 = 55;
    pub(crate) const ERROR_UNEXP_NET_ERR: i32 = 59;
    pub(crate) const ERROR_NETNAME_DELETED: i32 = 64;
    pub(crate) const ERROR_BAD_NET_NAME: i32 = 67;
    pub(crate) const ERROR_INVALID_NAME: i32 = 123;
    pub(crate) const ERROR_FILENAME_EXCED_RANGE: i32 = 206;
    pub(crate) const ERROR_DELETE_PENDING: i32 = 303;
    pub(crate) const ERROR_CLOUD_FILE_PROVIDER_NOT_RUNNING: i32 = 362;
    pub(crate) const ERROR_CLOUD_FILE_METADATA_CORRUPT: i32 = 363;
    pub(crate) const ERROR_CLOUD_FILE_PROPERTY_BLOB_CHECKSUM_MISMATCH: i32 = 366;
    pub(crate) const ERROR_CLOUD_FILE_PROPERTY_VERSION_NOT_SUPPORTED: i32 = 375;
    pub(crate) const ERROR_CLOUD_FILE_NOT_SUPPORTED: i32 = 379;
    pub(crate) const ERROR_CLOUD_FILE_READ_ONLY_VOLUME: i32 = 381;
    pub(crate) const ERROR_CLOUD_FILE_VALIDATION_FAILED: i32 = 383;
    pub(crate) const ERROR_CLOUD_FILE_AUTHENTICATION_FAILED: i32 = 386;
    pub(crate) const ERROR_CLOUD_FILE_INSUFFICIENT_RESOURCES: i32 = 387;
    pub(crate) const ERROR_CLOUD_FILE_NETWORK_UNAVAILABLE: i32 = 388;
    pub(crate) const ERROR_CLOUD_FILE_IN_USE: i32 = 391;
    pub(crate) const ERROR_CLOUD_FILE_PINNED: i32 = 392;
    pub(crate) const ERROR_CLOUD_FILE_REQUEST_ABORTED: i32 = 393;
    pub(crate) const ERROR_CLOUD_FILE_PROPERTY_CORRUPT: i32 = 394;
    pub(crate) const ERROR_CLOUD_FILE_ACCESS_DENIED: i32 = 395;
    pub(crate) const ERROR_CLOUD_FILE_INCOMPATIBLE_HARDLINKS: i32 = 396;
    pub(crate) const ERROR_CLOUD_FILE_PROPERTY_LOCK_CONFLICT: i32 = 397;
    pub(crate) const ERROR_CLOUD_FILE_REQUEST_CANCELED: i32 = 398;
    pub(crate) const ERROR_CLOUD_FILE_PROVIDER_TERMINATED: i32 = 404;
    pub(crate) const ERROR_CLOUD_FILE_REQUEST_TIMEOUT: i32 = 426;
    pub(crate) const ERROR_CLOUD_FILE_DEHYDRATION_DISALLOWED: i32 = 434;
    pub(crate) const ERROR_CLOUD_FILE_US_MESSAGE_TIMEOUT: i32 = 475;
    pub(crate) const ERROR_NETWORK_UNREACHABLE: i32 = 1231;
    pub(crate) const ERROR_HOST_UNREACHABLE: i32 = 1232;
    pub(crate) const ERROR_CANT_RESOLVE_FILENAME: i32 = 1921;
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
        | libc::ENOTCONN
        | libc::ETIMEDOUT => Class::Unavailable,
        libc::ELOOP => Class::Loop,
        libc::ENAMETOOLONG => Class::BadName,
        _ => Class::Other,
    }
}
