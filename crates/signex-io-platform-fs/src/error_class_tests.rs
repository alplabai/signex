//! Platform error codes keep their class (maintainer: an unsupported file
//! system, a transient failure and a missing permission are kept apart).

use crate::ConfineError;
use crate::error_class::win::*;
use crate::error_class::{Class, windows};

/// Every Windows code the table names, with its class: busy, unavailable
/// (network, a transient cloud file failure), permission, read-only, a bad
/// name, a link loop; the cloud file codes that are not transient, and any
/// other code, are left to the portable kind (`Io` with the cause).
const WINDOWS_TABLE: &[(&str, i32, Class)] = &[
    (
        "ERROR_ACCESS_DENIED",
        ERROR_ACCESS_DENIED,
        Class::Permission,
    ),
    ("ERROR_WRITE_PROTECT", ERROR_WRITE_PROTECT, Class::ReadOnly),
    (
        "ERROR_SHARING_VIOLATION",
        ERROR_SHARING_VIOLATION,
        Class::Busy,
    ),
    ("ERROR_LOCK_VIOLATION", ERROR_LOCK_VIOLATION, Class::Busy),
    ("ERROR_NOT_READY", ERROR_NOT_READY, Class::Unavailable),
    ("ERROR_REM_NOT_LIST", ERROR_REM_NOT_LIST, Class::Unavailable),
    ("ERROR_BAD_NETPATH", ERROR_BAD_NETPATH, Class::Unavailable),
    ("ERROR_NETWORK_BUSY", ERROR_NETWORK_BUSY, Class::Unavailable),
    (
        "ERROR_DEV_NOT_EXIST",
        ERROR_DEV_NOT_EXIST,
        Class::Unavailable,
    ),
    (
        "ERROR_UNEXP_NET_ERR",
        ERROR_UNEXP_NET_ERR,
        Class::Unavailable,
    ),
    (
        "ERROR_NETNAME_DELETED",
        ERROR_NETNAME_DELETED,
        Class::Unavailable,
    ),
    ("ERROR_BAD_NET_NAME", ERROR_BAD_NET_NAME, Class::Unavailable),
    ("ERROR_INVALID_NAME", ERROR_INVALID_NAME, Class::BadName),
    (
        "ERROR_FILENAME_EXCED_RANGE",
        ERROR_FILENAME_EXCED_RANGE,
        Class::BadName,
    ),
    (
        "ERROR_DELETE_PENDING",
        ERROR_DELETE_PENDING,
        Class::Permission,
    ),
    (
        "ERROR_CLOUD_FILE_PROVIDER_NOT_RUNNING",
        ERROR_CLOUD_FILE_PROVIDER_NOT_RUNNING,
        Class::Unavailable,
    ),
    (
        "ERROR_CLOUD_FILE_METADATA_CORRUPT",
        ERROR_CLOUD_FILE_METADATA_CORRUPT,
        Class::Other,
    ),
    (
        "ERROR_CLOUD_FILE_PROPERTY_BLOB_CHECKSUM_MISMATCH",
        ERROR_CLOUD_FILE_PROPERTY_BLOB_CHECKSUM_MISMATCH,
        Class::Other,
    ),
    (
        "ERROR_CLOUD_FILE_PROPERTY_VERSION_NOT_SUPPORTED",
        ERROR_CLOUD_FILE_PROPERTY_VERSION_NOT_SUPPORTED,
        Class::Other,
    ),
    (
        "ERROR_CLOUD_FILE_NOT_SUPPORTED",
        ERROR_CLOUD_FILE_NOT_SUPPORTED,
        Class::Other,
    ),
    (
        "ERROR_CLOUD_FILE_READ_ONLY_VOLUME",
        ERROR_CLOUD_FILE_READ_ONLY_VOLUME,
        Class::ReadOnly,
    ),
    (
        "ERROR_CLOUD_FILE_VALIDATION_FAILED",
        ERROR_CLOUD_FILE_VALIDATION_FAILED,
        Class::Other,
    ),
    (
        "ERROR_CLOUD_FILE_AUTHENTICATION_FAILED",
        ERROR_CLOUD_FILE_AUTHENTICATION_FAILED,
        Class::Other,
    ),
    (
        "ERROR_CLOUD_FILE_INSUFFICIENT_RESOURCES",
        ERROR_CLOUD_FILE_INSUFFICIENT_RESOURCES,
        Class::Unavailable,
    ),
    (
        "ERROR_CLOUD_FILE_NETWORK_UNAVAILABLE",
        ERROR_CLOUD_FILE_NETWORK_UNAVAILABLE,
        Class::Unavailable,
    ),
    (
        "ERROR_CLOUD_FILE_IN_USE",
        ERROR_CLOUD_FILE_IN_USE,
        Class::Busy,
    ),
    (
        "ERROR_CLOUD_FILE_PINNED",
        ERROR_CLOUD_FILE_PINNED,
        Class::Other,
    ),
    (
        "ERROR_CLOUD_FILE_REQUEST_ABORTED",
        ERROR_CLOUD_FILE_REQUEST_ABORTED,
        Class::Unavailable,
    ),
    (
        "ERROR_CLOUD_FILE_PROPERTY_CORRUPT",
        ERROR_CLOUD_FILE_PROPERTY_CORRUPT,
        Class::Other,
    ),
    (
        "ERROR_CLOUD_FILE_ACCESS_DENIED",
        ERROR_CLOUD_FILE_ACCESS_DENIED,
        Class::Permission,
    ),
    (
        "ERROR_CLOUD_FILE_INCOMPATIBLE_HARDLINKS",
        ERROR_CLOUD_FILE_INCOMPATIBLE_HARDLINKS,
        Class::Other,
    ),
    (
        "ERROR_CLOUD_FILE_PROPERTY_LOCK_CONFLICT",
        ERROR_CLOUD_FILE_PROPERTY_LOCK_CONFLICT,
        Class::Busy,
    ),
    (
        "ERROR_CLOUD_FILE_REQUEST_CANCELED",
        ERROR_CLOUD_FILE_REQUEST_CANCELED,
        Class::Unavailable,
    ),
    (
        "ERROR_CLOUD_FILE_PROVIDER_TERMINATED",
        ERROR_CLOUD_FILE_PROVIDER_TERMINATED,
        Class::Unavailable,
    ),
    (
        "ERROR_CLOUD_FILE_REQUEST_TIMEOUT",
        ERROR_CLOUD_FILE_REQUEST_TIMEOUT,
        Class::Unavailable,
    ),
    (
        "ERROR_CLOUD_FILE_DEHYDRATION_DISALLOWED",
        ERROR_CLOUD_FILE_DEHYDRATION_DISALLOWED,
        Class::Other,
    ),
    (
        "ERROR_CLOUD_FILE_US_MESSAGE_TIMEOUT",
        ERROR_CLOUD_FILE_US_MESSAGE_TIMEOUT,
        Class::Unavailable,
    ),
    (
        "ERROR_NETWORK_UNREACHABLE",
        ERROR_NETWORK_UNREACHABLE,
        Class::Unavailable,
    ),
    (
        "ERROR_HOST_UNREACHABLE",
        ERROR_HOST_UNREACHABLE,
        Class::Unavailable,
    ),
    (
        "ERROR_CANT_RESOLVE_FILENAME",
        ERROR_CANT_RESOLVE_FILENAME,
        Class::Loop,
    ),
];

#[test]
fn windows_error_codes_keep_their_class() {
    for &(name, code, class) in WINDOWS_TABLE {
        assert_eq!(windows(code), class, "{name} ({code})");
    }
    // ERROR_FILE_NOT_FOUND, ERROR_DISK_FULL: the portable kind decides.
    assert_eq!(windows(2), Class::Other);
    assert_eq!(windows(112), Class::Other);
}

/// Each named code is the Windows SDK's value (`windows_sys`).
#[cfg(windows)]
#[test]
fn the_named_windows_codes_are_the_sdk_values() {
    use windows_sys::Win32::Foundation as sdk;
    let sdk_values: &[(&str, u32)] = &[
        ("ERROR_ACCESS_DENIED", sdk::ERROR_ACCESS_DENIED),
        ("ERROR_WRITE_PROTECT", sdk::ERROR_WRITE_PROTECT),
        ("ERROR_SHARING_VIOLATION", sdk::ERROR_SHARING_VIOLATION),
        ("ERROR_LOCK_VIOLATION", sdk::ERROR_LOCK_VIOLATION),
        ("ERROR_NOT_READY", sdk::ERROR_NOT_READY),
        ("ERROR_REM_NOT_LIST", sdk::ERROR_REM_NOT_LIST),
        ("ERROR_BAD_NETPATH", sdk::ERROR_BAD_NETPATH),
        ("ERROR_NETWORK_BUSY", sdk::ERROR_NETWORK_BUSY),
        ("ERROR_DEV_NOT_EXIST", sdk::ERROR_DEV_NOT_EXIST),
        ("ERROR_UNEXP_NET_ERR", sdk::ERROR_UNEXP_NET_ERR),
        ("ERROR_NETNAME_DELETED", sdk::ERROR_NETNAME_DELETED),
        ("ERROR_BAD_NET_NAME", sdk::ERROR_BAD_NET_NAME),
        ("ERROR_INVALID_NAME", sdk::ERROR_INVALID_NAME),
        (
            "ERROR_FILENAME_EXCED_RANGE",
            sdk::ERROR_FILENAME_EXCED_RANGE,
        ),
        ("ERROR_DELETE_PENDING", sdk::ERROR_DELETE_PENDING),
        (
            "ERROR_CLOUD_FILE_PROVIDER_NOT_RUNNING",
            sdk::ERROR_CLOUD_FILE_PROVIDER_NOT_RUNNING,
        ),
        (
            "ERROR_CLOUD_FILE_METADATA_CORRUPT",
            sdk::ERROR_CLOUD_FILE_METADATA_CORRUPT,
        ),
        (
            "ERROR_CLOUD_FILE_PROPERTY_BLOB_CHECKSUM_MISMATCH",
            sdk::ERROR_CLOUD_FILE_PROPERTY_BLOB_CHECKSUM_MISMATCH,
        ),
        (
            "ERROR_CLOUD_FILE_PROPERTY_VERSION_NOT_SUPPORTED",
            sdk::ERROR_CLOUD_FILE_PROPERTY_VERSION_NOT_SUPPORTED,
        ),
        (
            "ERROR_CLOUD_FILE_NOT_SUPPORTED",
            sdk::ERROR_CLOUD_FILE_NOT_SUPPORTED,
        ),
        (
            "ERROR_CLOUD_FILE_READ_ONLY_VOLUME",
            sdk::ERROR_CLOUD_FILE_READ_ONLY_VOLUME,
        ),
        (
            "ERROR_CLOUD_FILE_VALIDATION_FAILED",
            sdk::ERROR_CLOUD_FILE_VALIDATION_FAILED,
        ),
        (
            "ERROR_CLOUD_FILE_AUTHENTICATION_FAILED",
            sdk::ERROR_CLOUD_FILE_AUTHENTICATION_FAILED,
        ),
        (
            "ERROR_CLOUD_FILE_INSUFFICIENT_RESOURCES",
            sdk::ERROR_CLOUD_FILE_INSUFFICIENT_RESOURCES,
        ),
        (
            "ERROR_CLOUD_FILE_NETWORK_UNAVAILABLE",
            sdk::ERROR_CLOUD_FILE_NETWORK_UNAVAILABLE,
        ),
        ("ERROR_CLOUD_FILE_IN_USE", sdk::ERROR_CLOUD_FILE_IN_USE),
        ("ERROR_CLOUD_FILE_PINNED", sdk::ERROR_CLOUD_FILE_PINNED),
        (
            "ERROR_CLOUD_FILE_REQUEST_ABORTED",
            sdk::ERROR_CLOUD_FILE_REQUEST_ABORTED,
        ),
        (
            "ERROR_CLOUD_FILE_PROPERTY_CORRUPT",
            sdk::ERROR_CLOUD_FILE_PROPERTY_CORRUPT,
        ),
        (
            "ERROR_CLOUD_FILE_ACCESS_DENIED",
            sdk::ERROR_CLOUD_FILE_ACCESS_DENIED,
        ),
        (
            "ERROR_CLOUD_FILE_INCOMPATIBLE_HARDLINKS",
            sdk::ERROR_CLOUD_FILE_INCOMPATIBLE_HARDLINKS,
        ),
        (
            "ERROR_CLOUD_FILE_PROPERTY_LOCK_CONFLICT",
            sdk::ERROR_CLOUD_FILE_PROPERTY_LOCK_CONFLICT,
        ),
        (
            "ERROR_CLOUD_FILE_REQUEST_CANCELED",
            sdk::ERROR_CLOUD_FILE_REQUEST_CANCELED,
        ),
        (
            "ERROR_CLOUD_FILE_PROVIDER_TERMINATED",
            sdk::ERROR_CLOUD_FILE_PROVIDER_TERMINATED,
        ),
        (
            "ERROR_CLOUD_FILE_REQUEST_TIMEOUT",
            sdk::ERROR_CLOUD_FILE_REQUEST_TIMEOUT,
        ),
        (
            "ERROR_CLOUD_FILE_DEHYDRATION_DISALLOWED",
            sdk::ERROR_CLOUD_FILE_DEHYDRATION_DISALLOWED,
        ),
        (
            "ERROR_CLOUD_FILE_US_MESSAGE_TIMEOUT",
            sdk::ERROR_CLOUD_FILE_US_MESSAGE_TIMEOUT,
        ),
        ("ERROR_NETWORK_UNREACHABLE", sdk::ERROR_NETWORK_UNREACHABLE),
        ("ERROR_HOST_UNREACHABLE", sdk::ERROR_HOST_UNREACHABLE),
        (
            "ERROR_CANT_RESOLVE_FILENAME",
            sdk::ERROR_CANT_RESOLVE_FILENAME,
        ),
    ];
    assert_eq!(sdk_values.len(), WINDOWS_TABLE.len());
    for (&(name, ours, _), &(sdk_name, theirs)) in WINDOWS_TABLE.iter().zip(sdk_values) {
        assert_eq!(name, sdk_name);
        assert_eq!(i64::from(ours), i64::from(theirs), "{name}");
    }
}

/// Unix errors become their typed variant, with their cause kept.
#[cfg(unix)]
#[test]
fn unix_errors_keep_their_typed_class() {
    let of = |code| ConfineError::from_io(std::io::Error::from_raw_os_error(code));
    assert!(matches!(of(libc::EBUSY), ConfineError::Busy(_)));
    assert!(matches!(of(libc::ETXTBSY), ConfineError::Busy(_)));
    assert!(matches!(of(libc::ESTALE), ConfineError::Unavailable(_)));
    assert!(matches!(of(libc::ETIMEDOUT), ConfineError::Unavailable(_)));
    assert!(matches!(of(libc::ENETDOWN), ConfineError::Unavailable(_)));
    assert!(matches!(
        of(libc::EHOSTUNREACH),
        ConfineError::Unavailable(_)
    ));
    assert!(matches!(
        of(libc::EACCES),
        ConfineError::PermissionNeeded(_)
    ));
    assert!(matches!(of(libc::EPERM), ConfineError::PermissionNeeded(_)));
    assert!(matches!(of(libc::EROFS), ConfineError::ReadOnly(_)));
    assert!(matches!(of(libc::ELOOP), ConfineError::Outside));
    assert!(matches!(
        of(libc::ENAMETOOLONG),
        ConfineError::UnsupportedName
    ));
    assert!(matches!(of(libc::ENOSPC), ConfineError::Io(_)));
    assert!(
        std::error::Error::source(&of(libc::EBUSY)).is_some(),
        "the cause is kept"
    );
}

/// Windows errors become their typed variant, with their cause kept.
#[cfg(windows)]
#[test]
fn windows_errors_keep_their_typed_class() {
    let of = |code| ConfineError::from_io(std::io::Error::from_raw_os_error(code));
    assert!(matches!(of(32), ConfineError::Busy(_)));
    assert!(matches!(of(64), ConfineError::Unavailable(_)));
    assert!(matches!(of(5), ConfineError::PermissionNeeded(_)));
    assert!(matches!(of(19), ConfineError::ReadOnly(_)));
}
