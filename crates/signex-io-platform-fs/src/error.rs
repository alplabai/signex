//! Why a confined read or write did not happen, one variant per cause, and
//! its [`ConfineKind`]. The adapter maps each to its port's failure; this
//! crate depends on no contract crate.

use std::fmt;
use std::io;

use crate::error_class::Class;

/// Why a confined read or write did not happen. Nothing was written when a
/// [`crate::Root::write`] answers one of these, apart from a stray temporary
/// file at most (see [`crate::Written`] for the cleanup a write that landed
/// reports). An append is not atomic: [`crate::Root::append`] answers
/// `WriteUnconfirmed` once it began writing, and any other variant before.
#[derive(Debug)]
#[non_exhaustive]
pub enum ConfineError {
    /// The file is not there (a read), in a folder that is.
    NotFound,
    /// The folder a read or write reaches into is not there, or (a write) is
    /// no longer where the write found it (its handle's folder was moved);
    /// nothing was written and no folder was made.
    MissingParentDir,
    /// The place resolves outside the root: by its path, through a link out
    /// of it, through a dangling link, or by the opened folder handle.
    Outside,
    /// A link at the name where the call does not follow one
    /// ([`crate::Links::Refuse`]), or one swapped in after the check; for an
    /// append, also a file with more than one name (a hard link).
    Link,
    /// Something other than a regular file is at the name.
    NotAFile,
    /// The file is larger than the read's cap.
    TooLarge { max_bytes: u64 },
    /// A write that only creates, or a rename that does not replace, found
    /// something at the name.
    AlreadyExists,
    /// The file or its file system is read-only.
    ReadOnly(io::Error),
    /// The platform has not granted access.
    PermissionNeeded(io::Error),
    /// The platform cannot hold the name (a NUL, a reserved character).
    UnsupportedName,
    /// A replace could not give the new file the replaced file's
    /// permissions (Windows: its DACL); nothing was replaced.
    PermissionsNotKept(io::Error),
    /// The folder's file system keeps no stable identity for it (Windows:
    /// FAT, exFAT, a share without file ids), so it cannot be bound as a
    /// root: an identity there could name another folder later.
    NoStableIdentity,
    /// A rename asked not to replace, where the platform or its file system
    /// cannot rename without replacing; nothing was renamed.
    NoReplaceUnsupported,
    /// Another handle holds the file or a lock on it (a sharing or lock
    /// violation, a busy file): transient, worth trying again later.
    Busy(io::Error),
    /// The storage did not answer (a network share gone, a cloud file
    /// provider down, a stale handle): transient, worth trying again later.
    Unavailable(io::Error),
    /// An append began writing and its end could not be confirmed: part or
    /// all of its bytes may be in the file.
    WriteUnconfirmed(io::Error),
    /// Any other failure, with the platform's cause.
    Io(io::Error),
}

/// The kind of a [`ConfineError`] without its platform cause: plain data an
/// adapter can keep, compare and copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ConfineKind {
    NotFound,
    MissingParentDir,
    Outside,
    Link,
    NotAFile,
    TooLarge { max_bytes: u64 },
    AlreadyExists,
    ReadOnly,
    PermissionNeeded,
    UnsupportedName,
    PermissionsNotKept,
    NoStableIdentity,
    NoReplaceUnsupported,
    Busy,
    Unavailable,
    WriteUnconfirmed,
    Io,
}

impl ConfineError {
    /// The kind of this error.
    #[must_use]
    pub fn kind(&self) -> ConfineKind {
        match self {
            Self::NotFound => ConfineKind::NotFound,
            Self::MissingParentDir => ConfineKind::MissingParentDir,
            Self::Outside => ConfineKind::Outside,
            Self::Link => ConfineKind::Link,
            Self::NotAFile => ConfineKind::NotAFile,
            Self::TooLarge { max_bytes } => ConfineKind::TooLarge {
                max_bytes: *max_bytes,
            },
            Self::AlreadyExists => ConfineKind::AlreadyExists,
            Self::ReadOnly(_) => ConfineKind::ReadOnly,
            Self::PermissionNeeded(_) => ConfineKind::PermissionNeeded,
            Self::UnsupportedName => ConfineKind::UnsupportedName,
            Self::PermissionsNotKept(_) => ConfineKind::PermissionsNotKept,
            Self::NoStableIdentity => ConfineKind::NoStableIdentity,
            Self::NoReplaceUnsupported => ConfineKind::NoReplaceUnsupported,
            Self::Busy(_) => ConfineKind::Busy,
            Self::Unavailable(_) => ConfineKind::Unavailable,
            Self::WriteUnconfirmed(_) => ConfineKind::WriteUnconfirmed,
            Self::Io(_) => ConfineKind::Io,
        }
    }

    /// The typed cause of a platform error, kept apart as the maintainer
    /// asked (an unsupported file system, a transient failure, a missing
    /// permission): the platform's own code decides first
    /// (`crate::error_class`), then the portable kind; `Io` for the rest.
    pub(crate) fn from_io(error: io::Error) -> Self {
        match error.raw_os_error().map(Class::of) {
            Some(Class::Busy) => return Self::Busy(error),
            Some(Class::Unavailable) => return Self::Unavailable(error),
            Some(Class::Permission) => return Self::PermissionNeeded(error),
            Some(Class::ReadOnly) => return Self::ReadOnly(error),
            Some(Class::BadName) => return Self::UnsupportedName,
            Some(Class::Loop) => return Self::Outside,
            Some(Class::Other) | None => {}
        }
        match error.kind() {
            io::ErrorKind::NotFound => Self::NotFound,
            io::ErrorKind::AlreadyExists => Self::AlreadyExists,
            io::ErrorKind::ReadOnlyFilesystem => Self::ReadOnly(error),
            io::ErrorKind::PermissionDenied => Self::PermissionNeeded(error),
            io::ErrorKind::InvalidFilename => Self::UnsupportedName,
            _ => Self::Io(error),
        }
    }
}

impl fmt::Display for ConfineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => f.write_str("the file is not there"),
            Self::MissingParentDir => f.write_str("the folder it belongs in is not there"),
            Self::Outside => f.write_str("it is outside the confined folder, or a link out of it"),
            Self::Link => f.write_str("it is a link, or changed since it was checked"),
            Self::NotAFile => f.write_str("it is not a regular file"),
            Self::TooLarge { max_bytes } => write!(f, "it is larger than {}", size(*max_bytes)),
            Self::AlreadyExists => f.write_str("something is already there"),
            Self::ReadOnly(cause) => write!(f, "it is read-only: {cause}"),
            Self::PermissionNeeded(cause) => write!(f, "access was not granted: {cause}"),
            Self::UnsupportedName => f.write_str("this platform cannot hold its name"),
            Self::PermissionsNotKept(cause) => {
                write!(f, "the file's permissions could not be kept: {cause}")
            }
            Self::NoStableIdentity => {
                f.write_str("its file system keeps no stable identity for the folder")
            }
            Self::NoReplaceUnsupported => {
                f.write_str("its file system cannot rename without replacing")
            }
            Self::Busy(cause) => write!(f, "it is in use elsewhere: {cause}"),
            Self::Unavailable(cause) => write!(f, "its storage is not available: {cause}"),
            Self::WriteUnconfirmed(cause) => {
                write!(f, "the write began and its end was not confirmed: {cause}")
            }
            Self::Io(cause) => cause.fmt(f),
        }
    }
}

/// `bytes` in the largest binary unit that holds it exactly ("1 GiB",
/// "512 KiB"), else in bytes, so a message never rounds a limit.
fn size(bytes: u64) -> String {
    const UNITS: [(u64, &str); 3] = [(1 << 30, "GiB"), (1 << 20, "MiB"), (1 << 10, "KiB")];
    UNITS
        .iter()
        .find(|(unit, _)| bytes >= *unit && bytes.is_multiple_of(*unit))
        .map_or_else(
            || format!("{bytes} bytes"),
            |(unit, name)| format!("{} {name}", bytes / unit),
        )
}

impl std::error::Error for ConfineError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::ReadOnly(cause)
            | Self::PermissionNeeded(cause)
            | Self::PermissionsNotKept(cause)
            | Self::Busy(cause)
            | Self::Unavailable(cause)
            | Self::WriteUnconfirmed(cause)
            | Self::Io(cause) => Some(cause),
            _ => None,
        }
    }
}
