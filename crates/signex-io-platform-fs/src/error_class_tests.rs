//! Platform error codes keep their class (maintainer: an unsupported file
//! system, a transient failure and a missing permission are kept apart).

use crate::ConfineError;
use crate::error_class::{Class, windows};

/// Windows error codes: busy, unavailable (network, cloud file), permission,
/// read-only, a bad name, a link loop; anything else is left to the
/// portable kind.
#[test]
fn windows_error_codes_keep_their_class() {
    for (code, class) in [
        (32, Class::Busy),
        (33, Class::Busy),
        (64, Class::Unavailable),
        (53, Class::Unavailable),
        (59, Class::Unavailable),
        (362, Class::Unavailable),
        (426, Class::Unavailable),
        (5, Class::Permission),
        (19, Class::ReadOnly),
        (123, Class::BadName),
        (1921, Class::Loop),
        (2, Class::Other),
        (112, Class::Other),
    ] {
        assert_eq!(windows(code), class, "{code}");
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
