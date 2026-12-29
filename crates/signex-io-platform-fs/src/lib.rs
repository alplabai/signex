//! `signex-io-platform-fs`: the confined file access that adapters share, an
//! `io-block` crate (ADR-0006, "Where the adapters live"; the role and this
//! crate decided 2026-12-16 and 2026-12-17, Hakan).
//!
//! A [`Root`] is a folder that reads and writes must stay inside, opened and
//! bound by its identity once by the configurator (Unix keeps the root
//! folder open; Windows keeps no handle between uses and checks the
//! identity at each one). A read or a
//! write first checks the place by path (links followed), then opens its
//! folder and decides on the opened handle: on Unix the handle must walk up
//! through `..` to the root, on Windows the held handle's final path must be
//! the folder asked for, inside the root. The file is then opened, created
//! or replaced relative to that handle (`openat`, `NtCreateFile` with
//! `RootDirectory`), never through a link at its name unless [`Links::FollowInside`]
//! says so and the link leads to a regular file inside the root. The same
//! way a root makes folders beneath it, opens a sub-root, appends, renames
//! inside itself and reads a file's head up to a cap.
//!
//! Mechanism only: no domain knowledge, no authorization policy, no port
//! implementation. What a refusal means for a caller is the adapter's
//! mapping of [`ConfineError`]; best-effort cleanup failures come back in
//! [`Written::notes`], and a write that landed other than asked in
//! [`Written::warnings`], for the adapter to report.
//!
//! The app's `confined_fs` and `handle_fs` are frozen copies of the same
//! mechanisms until their last caller moves behind a port
//! (`docs/architecture/confine-freeze.md`).

#[cfg(any(windows, test))]
mod dacl_entries;
mod error;
mod error_class;
#[cfg(test)]
mod error_class_tests;
mod files;
mod folders;
#[cfg(unix)]
mod handle;
#[cfg(test)]
mod icacls_lines;
#[cfg(unix)]
#[path = "unix.rs"]
mod imp;
#[cfg(windows)]
#[path = "windows.rs"]
mod imp;
#[cfg(target_os = "macos")]
mod macos_volume;
mod made;
mod own;
#[cfg(test)]
mod own_tests;
#[cfg(all(test, unix))]
mod own_tests_unix;
mod probe;
mod root;
#[cfg(all(test, target_os = "macos"))]
mod tests_macos;
#[cfg(windows)]
mod windows_dacl;
#[cfg(windows)]
mod windows_handle;
#[cfg(all(test, windows))]
mod windows_link_tests;
#[cfg(windows)]
mod windows_nt;

#[cfg(test)]
mod tests;
#[cfg(all(test, unix))]
mod tests_unix;
#[cfg(all(test, windows))]
mod tests_windows;
#[cfg(all(test, unix))]
mod unix_landing_tests;

pub use error::{ConfineError, ConfineKind};
pub use files::RenameLanding;
pub use own::OwnName;
pub use probe::{PlaceKind, Probed};
pub use root::{Landing, Links, Root, Unwritten, WriteWarning, Written, is_mark, marked_temp_name};

/// Whether a Windows handle opened as itself (`FILE_FLAG_OPEN_REPARSE_POINT`)
/// with `attributes` and reparse `tag` is a link: a reparse point whose tag
/// is a name surrogate (a symbolic link, a junction). A cloud-file
/// placeholder or a deduplicated file is a reparse point too, but not a link.
#[cfg(any(windows, test))]
pub(crate) fn reparse_is_a_link(attributes: u32, tag: u32) -> bool {
    /// `FILE_ATTRIBUTE_REPARSE_POINT`.
    const REPARSE_POINT: u32 = 0x400;
    /// The name-surrogate bit of a reparse tag (`IsReparseTagNameSurrogate`).
    const NAME_SURROGATE: u32 = 0x2000_0000;
    attributes & REPARSE_POINT != 0 && tag & NAME_SURROGATE != 0
}

/// Whether a Windows folder's 128-bit file `id`, on a volume with file
/// system `flags`, names that folder for as long as it exists: the volume
/// opens files by id (`FILE_SUPPORTS_OPEN_BY_FILE_ID`, set by NTFS and
/// `ReFS`, not by FAT or exFAT), and the id is neither zero nor the invalid
/// id (all bits set).
#[cfg(any(windows, test))]
pub(crate) fn keeps_file_ids(flags: u32, id: &[u8; 16]) -> bool {
    opens_by_file_id(flags) && *id != [0; 16] && *id != [0xFF; 16]
}

/// Whether a macOS volume's format capabilities say its object ids persist
/// (`VOL_CAP_FMT_PERSISTENTOBJECTIDS`): the bit both valid and set. Measured
/// 2026-12-18 on disk images: APFS and HFS+ set; FAT32 (`msdos`) and exFAT
/// valid but clear.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn keeps_object_ids(valid: u32, set: u32) -> bool {
    /// `VOL_CAP_FMT_PERSISTENTOBJECTIDS`.
    const PERSISTENT_OBJECT_IDS: u32 = 0x0000_0001;
    valid & PERSISTENT_OBJECT_IDS != 0 && set & PERSISTENT_OBJECT_IDS != 0
}

/// Whether a Windows volume with file system `flags` says it opens files by
/// id (`FILE_SUPPORTS_OPEN_BY_FILE_ID`): a necessary condition for a stable
/// identity, checked before any id is asked for.
#[cfg(any(windows, test))]
pub(crate) fn opens_by_file_id(flags: u32) -> bool {
    /// `FILE_SUPPORTS_OPEN_BY_FILE_ID`.
    const OPEN_BY_FILE_ID: u32 = 0x0100_0000;
    flags & OPEN_BY_FILE_ID != 0
}

/// Whether a Windows error `code` from an identity query (the volume flags,
/// `FileIdInfo`, the volume GUID) means the volume does not support it:
/// `ERROR_INVALID_FUNCTION`, `ERROR_NOT_SUPPORTED`,
/// `ERROR_INVALID_PARAMETER`, `ERROR_INVALID_LEVEL`. Such a volume binds no
/// root (`NoStableIdentity`); any other failure keeps its own kind.
#[cfg(any(windows, test))]
pub(crate) fn query_unsupported(code: i32) -> bool {
    matches!(code, 1 | 50 | 87 | 124)
}

/// The volume part of a Windows `VOLUME_NAME_GUID` final path
/// (`\\?\Volume{..}`), `None` when it has none.
#[cfg(any(windows, test))]
pub(crate) fn volume_of(final_path: &str) -> Option<&str> {
    let rest = final_path.strip_prefix(r"\\?\Volume{")?;
    let end = rest.find('}')?;
    final_path.get(..r"\\?\Volume{".len() + end + 1)
}

/// Whether `name` is a plain Windows file name, one the `\\?\` namespace
/// does not take for something else: no stream (`:`), no character Windows
/// reserves (`<>"|?*`, controls), no trailing dot or space, and no device
/// (`CON`, `PRN`, `AUX`, `NUL`, `CONIN$`, `CONOUT$`, `COM0`-`COM9`,
/// `LPT0`-`LPT9`, the superscript-digit forms too), whatever the case and
/// with or without an extension.
#[cfg(any(windows, test))]
pub(crate) fn is_plain_windows_name(name: &str) -> bool {
    const RESERVED: &[char] = &[':', '<', '>', '"', '|', '?', '*'];
    if name.is_empty()
        || name.ends_with(['.', ' '])
        || name
            .chars()
            .any(|c| c.is_control() || RESERVED.contains(&c))
    {
        return false;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    let numbered = |prefix: &str| {
        stem.strip_prefix(prefix).is_some_and(|rest| {
            matches!(
                rest,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    };
    let device = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    );
    !(device || numbered("COM") || numbered("LPT"))
}
