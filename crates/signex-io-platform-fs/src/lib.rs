//! `signex-io-platform-fs`: the confined file access that adapters share, an
//! `io-block` crate (ADR-0006, "Where the adapters live"; the role and this
//! crate decided 2026-12-16 and 2026-12-17, Hakan).
//!
//! A [`Root`] is a folder that reads and writes must stay inside, opened and
//! held once by the configurator. A read or a
//! write first checks the place by path (links followed), then opens its
//! folder and decides on the opened handle: on Unix the handle must walk up
//! through `..` to the root, on Windows the held handle's final path must lie
//! inside it. The file is then opened, created or replaced relative to that
//! handle, never through a link at its name unless [`Links::FollowInside`]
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

mod error;
mod files;
mod folders;
#[cfg(unix)]
mod handle;
#[cfg(unix)]
#[path = "unix.rs"]
mod imp;
#[cfg(windows)]
#[path = "windows.rs"]
mod imp;
mod root;
#[cfg(windows)]
mod windows_dacl;
#[cfg(windows)]
mod windows_handle;

#[cfg(test)]
mod tests;
#[cfg(all(test, unix))]
mod tests_unix;
#[cfg(all(test, windows))]
mod tests_windows;

pub use error::{ConfineError, ConfineKind};
pub use files::RenameLanding;
pub use root::{Landing, Links, Root, Unwritten, WriteWarning, Written};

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
    /// `FILE_SUPPORTS_OPEN_BY_FILE_ID`.
    const OPEN_BY_FILE_ID: u32 = 0x0100_0000;
    flags & OPEN_BY_FILE_ID != 0 && *id != [0; 16] && *id != [0xFF; 16]
}

/// Whether the Windows error `code` from a hard link means the volume makes
/// no hard links (FAT and exFAT answer `ERROR_INVALID_FUNCTION`, some
/// redirectors `ERROR_NOT_SUPPORTED` or `ERROR_CALL_NOT_IMPLEMENTED`;
/// `ERROR_NOT_SAME_DEVICE` a link across volumes). Only these fall back to
/// the claim, as on Unix; any other error fails the write.
#[cfg(any(windows, test))]
pub(crate) fn makes_no_hard_links(code: i32) -> bool {
    /// `ERROR_INVALID_FUNCTION`, `ERROR_NOT_SAME_DEVICE`,
    /// `ERROR_NOT_SUPPORTED`, `ERROR_CALL_NOT_IMPLEMENTED`.
    const NO_HARD_LINKS: [i32; 4] = [1, 17, 50, 120];
    NO_HARD_LINKS.contains(&code)
}
