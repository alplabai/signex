//! The root a read or write stays inside, and the checks by path that come
//! before the platform's checks on the opened handles (`unix.rs`,
//! `windows.rs`).

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::ConfineError;
use crate::imp;

/// How a write lands at its name. A write never makes a folder: the folder
/// must be there (making one is the caller's decision).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Landing {
    /// Replace what is there through a temporary file renamed over it, or
    /// create the file.
    Replace,
    /// [`Landing::Replace`], except on a Unix volume that refuses to set a
    /// mode (some FUSE and SMB mounts): the new file lands with the mode the
    /// volume gave it when that lets nobody do more than the replaced file's
    /// did ([`WriteWarning::ModeNotKept`]). Windows: as `Replace`.
    ReplaceWhereModesAreFixed,
    /// Only where nothing is (`AlreadyExists` when something is): the bytes
    /// are written in full to a temporary file first and then put under the
    /// name without replacing, so a reader never sees a partial file.
    /// Windows renames the temporary file's own handle to the name, refusing
    /// to replace. Unix uses a primitive that is create-only by itself: the
    /// platform's rename that never replaces, else a hard link (`linkat`).
    /// A file system with neither answers `NoReplaceUnsupported`; there is
    /// no claim-then-rename fallback, which could replace a file another
    /// program put at the name.
    New,
}

/// What a write does with a link at its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Links {
    /// Refuse it (`ConfineError::Link`).
    Refuse,
    /// Write the file it leads to, in place, when that is a regular file
    /// inside the root; the link is kept. A dangling link, or one that leads
    /// out of the root, is refused (`Outside`) and nothing is created.
    FollowInside,
}

/// A write that landed.
#[derive(Debug, Default)]
#[non_exhaustive]
pub struct Written {
    /// Best-effort steps after the bytes landed that failed (making the new
    /// name durable, removing a temporary file): the write stands, and the
    /// adapter reports these.
    pub notes: Vec<io::Error>,
    /// What landed other than asked: the write stands, and the adapter logs
    /// these.
    pub warnings: Vec<WriteWarning>,
}

/// A write that landed, but not quite as asked.
#[derive(Debug)]
#[non_exhaustive]
pub enum WriteWarning {
    /// A new file's default permissions could not be read or given, so it
    /// landed owner-only (Unix `0o600`), never wider (decided 2026-12-17,
    /// Hakan: a new file whose permissions cannot be set stays at `0o600`).
    LeftPrivate(ConfineError),
    /// The volume refused the replaced file's mode, so the new file has the
    /// one the volume gave it, no wider ([`Landing::ReplaceWhereModesAreFixed`]).
    ModeNotKept(io::Error),
}

impl std::fmt::Display for WriteWarning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::LeftPrivate(cause) => write!(
                f,
                "the new file was left readable by its owner only, since its permissions could not be set: {cause}"
            ),
            Self::ModeNotKept(cause) => write!(
                f,
                "the volume refused the replaced file's permissions, so the file has the volume's own: {cause}"
            ),
        }
    }
}

/// A write that did not land: why, and the cleanup that failed on the way
/// (a temporary file left behind), for the adapter to
/// report.
#[derive(Debug)]
#[non_exhaustive]
pub struct Unwritten {
    pub cause: ConfineError,
    pub notes: Vec<io::Error>,
}

impl From<ConfineError> for Unwritten {
    fn from(cause: ConfineError) -> Self {
        Self {
            cause,
            notes: Vec::new(),
        }
    }
}

/// A folder that confined reads and writes stay inside, bound by its
/// identity when [`Root::open`] opened it. Every read and write is checked
/// against that identity; it is never taken from the path again, so a root
/// moved or swapped for a link after it was opened does not move the confine
/// (write-ledger.md, B7: the configurator opens the roots). Each read and
/// write first checks that the bound folder is still at its path: a root
/// gone from there is `MissingParentDir`, and anything else there (another
/// folder, a link) is `Outside`. After an authorized move the configurator
/// opens the root again at its new place.
#[derive(Debug)]
pub struct Root {
    /// The folder, links followed, as it was when it was opened.
    pub(crate) path: PathBuf,
    /// Unix: the folder itself, held so its inode is not reused while `id`
    /// names it. Windows holds nothing between uses, so a bound root never
    /// stops the folder or its parent from being renamed (decided
    /// 2026-12-17, Hakan); `id` is exact there without a hold.
    #[cfg(unix)]
    pub(crate) handle: File,
    /// The folder's identity, taken once when the configurator opened it.
    /// Unix: device and inode, which the opened folder of a file must reach
    /// by walking up. Windows: volume serial and 128-bit file id, which the
    /// object at `path` must have at each use.
    pub(crate) id: imp::Identity,
}

/// What a name in a held folder is, the link itself if it is one.
pub(crate) enum Entry {
    Nothing,
    Link,
    File { read_only: bool },
    Other,
}

impl Root {
    /// Open the folder at `dir`, links followed, and bind its identity. Done
    /// once, by the configurator, when it grants the root.
    ///
    /// # Errors
    ///
    /// The folder cannot be resolved or opened, or it is not a folder; on
    /// Windows, `NoStableIdentity` where the volume keeps no stable file id.
    pub fn open(dir: &Path) -> Result<Self, ConfineError> {
        let path = std::fs::canonicalize(dir).map_err(ConfineError::from_io)?;
        let handle = imp::open_root(&path)?;
        let id = imp::identity(&handle)?;
        Ok(Self {
            path,
            #[cfg(unix)]
            handle,
            id,
        })
    }

    /// The root folder, links followed, as it was when it was opened.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whether `other` was bound to the same folder as this root: same
    /// identity, wherever either path now points. A rebind after an
    /// authorized rename compares the old binding with the new one.
    #[must_use]
    pub fn is_same_folder(&self, other: &Root) -> bool {
        self.id == other.id
    }

    /// Open the regular file at `path` to read, which must resolve (links
    /// followed) inside the root and be opened there through its folder's
    /// handle.
    ///
    /// # Errors
    ///
    /// A missing file is `NotFound`, a missing folder `MissingParentDir`; a
    /// bound root no longer at its path, a place outside it or a link out of
    /// it is refused, and anything but a regular file is `NotAFile`.
    pub fn open_read(&self, path: &Path) -> Result<File, ConfineError> {
        require_plain_names(path)?;
        imp::root_in_place(self)?;
        let resolved = self.resolve_inside(path, ConfineError::NotFound)?;
        let (folder, name) = split(&resolved)?;
        self.require_inside(folder)?;
        let held = imp::open_folder(self, folder)?;
        let file = imp::open_file(&held, name)?;
        let meta = file.metadata().map_err(ConfineError::from_io)?;
        if !meta.is_file() {
            return Err(ConfineError::NotAFile);
        }
        Ok(file)
    }

    /// Read at most `max_bytes` of the regular file at `path`, opened as
    /// [`Root::open_read`] opens it.
    ///
    /// # Errors
    ///
    /// As [`Root::open_read`], and `TooLarge` for a file over `max_bytes`.
    pub fn read(&self, path: &Path, max_bytes: u64) -> Result<Vec<u8>, ConfineError> {
        read_capped(self.open_read(path)?, max_bytes)
    }

    /// Write `bytes` at `target` crash-safely, as `landing` says, into its
    /// folder as opened and found inside the root. The folder must exist.
    /// Something other than a regular file at the name, and a read-only
    /// file, are refused; a link at the name as `links` says.
    ///
    /// # Errors
    ///
    /// [`Unwritten`] names why nothing landed: the bound root no longer at
    /// its path, a missing folder, a place outside the root, something at
    /// the name a new file may not replace, a read-only file, permissions
    /// that cannot be kept, or the platform's IO error.
    pub fn write(
        &self,
        target: &Path,
        bytes: &[u8],
        landing: Landing,
        links: Links,
    ) -> Result<Written, Unwritten> {
        self.write_from(target, &mut &bytes[..], landing, links)
    }

    /// [`Root::write`] of what `source` reads, streamed into the temporary
    /// file, so a large file is written without holding it in memory.
    ///
    /// # Errors
    ///
    /// As [`Root::write`]; an error reading `source` is the platform's IO
    /// error, and nothing lands.
    pub fn write_from(
        &self,
        target: &Path,
        bytes: &mut dyn io::Read,
        landing: Landing,
        links: Links,
    ) -> Result<Written, Unwritten> {
        self.write_from_named(target, bytes, landing, links, TempName::Fresh)
    }

    /// [`Root::write_from`] through a temporary file named
    /// [`marked_temp_name`] of the target's name and `mark` (#4173): a
    /// caller that records `mark` before the write can tell a temporary file
    /// a crash left behind from any other file. `mark` is 32 lowercase hex
    /// digits; a temporary file already at that name stops the write.
    ///
    /// # Errors
    ///
    /// As [`Root::write_from`]; another `mark` is `UnsupportedName`.
    pub fn write_from_marked(
        &self,
        target: &Path,
        bytes: &mut dyn io::Read,
        landing: Landing,
        links: Links,
        mark: &str,
    ) -> Result<Written, Unwritten> {
        if !is_mark(mark) {
            return Err(ConfineError::UnsupportedName.into());
        }
        self.write_from_named(target, bytes, landing, links, TempName::Marked(mark))
    }

    fn write_from_named(
        &self,
        target: &Path,
        bytes: &mut dyn io::Read,
        landing: Landing,
        links: Links,
        temp: TempName<'_>,
    ) -> Result<Written, Unwritten> {
        require_plain_names(target)?;
        imp::root_in_place(self)?;
        let Parent { folder, name, held } = self.hold_parent(target)?;
        match imp::entry(&held, name)? {
            Entry::Nothing => {}
            // Anything at the name, a link included, is taken for a new file.
            _ if landing == Landing::New => {
                return Err(ConfineError::AlreadyExists.into());
            }
            Entry::Link => {
                if links == Links::Refuse {
                    return Err(ConfineError::Link.into());
                }
                // The link's own target, resolved and checked from the start;
                // a link found there again is refused, so this recurses once.
                let lead = self.resolve_inside(&folder.join(name), ConfineError::NotFound)?;
                drop(held);
                return self.write_from_named(&lead, bytes, landing, Links::Refuse, temp);
            }
            Entry::Other => return Err(ConfineError::NotAFile.into()),
            Entry::File { read_only: true } => {
                return Err(ConfineError::ReadOnly(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "the file is read-only",
                ))
                .into());
            }
            Entry::File { read_only: false } => {}
        }
        imp::write(self, &held, &folder, name, bytes, landing, temp)
    }

    /// The folder `target` names, links followed and found inside the root,
    /// opened and held, with the name in it. A folder that is not there is
    /// `MissingParentDir`.
    pub(crate) fn hold_parent<'a>(&self, target: &'a Path) -> Result<Parent<'a>, ConfineError> {
        let name = target.file_name().ok_or(ConfineError::UnsupportedName)?;
        let parent = match target.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent,
            _ => Path::new("."),
        };
        let folder = self.resolve_inside(parent, ConfineError::MissingParentDir)?;
        self.require_inside(&folder)?;
        let held = imp::open_folder(self, &folder)?;
        Ok(Parent { folder, name, held })
    }

    pub(crate) fn require_inside(&self, folder: &Path) -> Result<(), ConfineError> {
        if folder.starts_with(&self.path) {
            Ok(())
        } else {
            Err(ConfineError::Outside)
        }
    }
}

/// The held folder of a place, as [`Root::hold_parent`] found it.
pub(crate) struct Parent<'a> {
    /// The folder, links followed.
    pub(crate) folder: PathBuf,
    /// The place's name in it.
    pub(crate) name: &'a OsStr,
    pub(crate) held: imp::Folder,
}

impl Root {
    /// `path` resolved (links followed); when it does not resolve, why, with
    /// containment decided first: the deepest part of `path` that resolves
    /// decides, so a place under a part outside the root, or under a link
    /// that does not resolve, is `Outside` whatever the error below it
    /// (missing, no permission, not a folder). Only below a part confirmed
    /// inside does the error tell more: `path`'s own name missing is
    /// `missing_here`, a folder above it missing `MissingParentDir`, any
    /// other error its own kind.
    pub(crate) fn resolve_inside(
        &self,
        path: &Path,
        missing_here: ConfineError,
    ) -> Result<PathBuf, ConfineError> {
        let (resolved, part) = self.deepest_inside(path)?;
        match path
            .strip_prefix(part)
            .map(|below| below.components().count())
        {
            Ok(0) => Ok(resolved),
            Ok(1) => Err(missing_here),
            _ => Err(ConfineError::MissingParentDir),
        }
    }

    /// The deepest part of `path` that resolves (links followed), resolved
    /// and as given, once it is confirmed inside the root; a part outside,
    /// or a link that does not resolve, is `Outside`, whatever the error
    /// below it. An error below that part other than a missing name is
    /// returned only once the part is confirmed inside.
    pub(crate) fn deepest_inside<'p>(
        &self,
        path: &'p Path,
    ) -> Result<(PathBuf, &'p Path), ConfineError> {
        let parts = path.ancestors().filter(|part| !part.as_os_str().is_empty());
        let mut deeper = None;
        for part in parts {
            match std::fs::canonicalize(part) {
                Ok(resolved) if !resolved.starts_with(&self.path) => {
                    return Err(ConfineError::Outside);
                }
                Ok(resolved) => {
                    return match deeper {
                        Some(error) => Err(error),
                        None => Ok((resolved, part)),
                    };
                }
                // A link that does not resolve (dangling, or into a place it
                // cannot be followed) leads nowhere it may name.
                Err(_) if is_link(part) => return Err(ConfineError::Outside),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => {
                    deeper.get_or_insert_with(|| ConfineError::from_io(error));
                }
            }
        }
        // Nothing resolved, so nothing is confirmed inside.
        Err(ConfineError::Outside)
    }
}

/// Read at most `max_bytes` of the open `file`.
///
/// # Errors
///
/// `TooLarge` for a file over `max_bytes`, also one that grew after its size
/// was read; the platform's IO error.
pub(crate) fn read_capped(file: File, max_bytes: u64) -> Result<Vec<u8>, ConfineError> {
    let meta = file.metadata().map_err(ConfineError::from_io)?;
    if meta.len() > max_bytes {
        return Err(ConfineError::TooLarge { max_bytes });
    }
    // One byte past the cap tells a file that grew from one that fits.
    let mut bytes = Vec::new();
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(ConfineError::from_io)?;
    if bytes.len() as u64 > max_bytes {
        return Err(ConfineError::TooLarge { max_bytes });
    }
    Ok(bytes)
}

/// Windows: refuse `path` (`UnsupportedName`) when one of its names is not a
/// plain file name (`crate::is_plain_windows_name`): a stream, a device, a
/// trailing dot or space would be taken literally under `\\?\`. Checked
/// before anything is opened.
#[cfg(windows)]
pub(crate) fn require_plain_names(path: &Path) -> Result<(), ConfineError> {
    let plain = path.components().all(|part| match part {
        std::path::Component::Normal(name) => crate::is_plain_windows_name(&name.to_string_lossy()),
        _ => true,
    });
    if plain {
        Ok(())
    } else {
        Err(ConfineError::UnsupportedName)
    }
}

/// Elsewhere every name the platform can hold passes (a NUL is refused when
/// the name is made a C string).
#[cfg(not(windows))]
#[allow(
    clippy::unnecessary_wraps,
    reason = "one signature with the Windows twin, which refuses names"
)]
pub(crate) fn require_plain_names(_path: &Path) -> Result<(), ConfineError> {
    Ok(())
}

/// Whether `path` is a link itself: one `symlink_metadata`, never followed.
pub(crate) fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

fn split(resolved: &Path) -> Result<(&Path, &OsStr), ConfineError> {
    match (resolved.parent(), resolved.file_name()) {
        (Some(folder), Some(name)) => Ok((folder, name)),
        _ => Err(ConfineError::NotAFile),
    }
}

/// A name for the temporary file of a write to `name`, unique per call in
/// this process.
pub(crate) fn temp_name(name: &OsStr) -> OsString {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let mut temp = name.to_os_string();
    temp.push(format!(
        ".{}-{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    temp
}

/// How a write names its temporary file.
#[derive(Debug, Clone, Copy)]
pub(crate) enum TempName<'a> {
    /// [`temp_name`]: fresh per call in this process.
    Fresh,
    /// [`marked_temp_name`] with the caller's mark (#4173).
    Marked(&'a str),
}

impl TempName<'_> {
    /// The temporary name for a write to `name`.
    pub(crate) fn for_target(self, name: &OsStr) -> OsString {
        match self {
            Self::Fresh => temp_name(name),
            Self::Marked(mark) => marked_temp_name(name, mark),
        }
    }
}

/// The temporary name [`Root::write_from_marked`] gives a write to `name`
/// with `mark`: `<name>.<mark>.tmp`.
pub fn marked_temp_name(name: &OsStr, mark: &str) -> OsString {
    let mut temp = name.to_os_string();
    temp.push(format!(".{mark}.tmp"));
    temp
}

/// Whether `mark` is 32 lowercase hex digits, a mark a temporary name may
/// carry.
pub fn is_mark(mark: &str) -> bool {
    mark.len() == 32
        && mark
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// How many temporary names a write tries before giving up.
pub(crate) const TEMP_ATTEMPTS: usize = 8;

#[cfg(test)]
thread_local! {
    /// Runs once right before a write lands its temporary file, so a test
    /// can move the folder at that moment.
    pub(crate) static BEFORE_LAND: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
    /// Runs once right after a write created its temporary file, before any
    /// byte is in it, so a test can look at the file.
    pub(crate) static TEMP_CREATED: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
    /// Runs once right before a folder is opened to be held, after the root
    /// was first checked, so a test can swap the root at that moment.
    pub(crate) static BEFORE_HOLD: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
    /// Runs once right before a Windows reparse point is opened again, after
    /// its first handle closed, so a test can swap the name at that moment.
    pub(crate) static BEFORE_REOPEN: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
    /// Runs once right before a rename is made, after its names were
    /// checked, so a test can put a file at the target at that moment.
    pub(crate) static BEFORE_RENAME: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
    /// Runs once right before a Unix write reads the mode it keeps, after
    /// the name was checked, so a test can swap the name at that moment.
    pub(crate) static BEFORE_MODE: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
    /// Set, the next permission copy to a temporary file (Unix mode,
    /// Windows DACL) fails with this system error, so a test can see the
    /// replace refused.
    pub(crate) static FAIL_PERMISSION_COPY: std::cell::Cell<Option<i32>> =
        const { std::cell::Cell::new(None) };
}

/// The test hook of [`FAIL_PERMISSION_COPY`]: an error in place of the
/// permission copy; nothing outside tests.
#[cfg_attr(
    not(test),
    allow(
        clippy::unnecessary_wraps,
        reason = "the error comes only from the test hook; callers handle it the same way"
    )
)]
pub(crate) fn permission_copy_fault() -> io::Result<()> {
    #[cfg(test)]
    if let Some(code) = FAIL_PERMISSION_COPY.with(std::cell::Cell::take) {
        return Err(io::Error::from_raw_os_error(code));
    }
    Ok(())
}

/// The test hook of [`BEFORE_HOLD`]; nothing outside tests.
#[cfg_attr(
    unix,
    allow(dead_code, reason = "only the Windows folder hold calls it")
)]
pub(crate) fn before_hold() {
    #[cfg(test)]
    BEFORE_HOLD.with(|hook| {
        if let Some(hook) = hook.borrow_mut().take() {
            hook();
        }
    });
}

/// The test hook of [`BEFORE_MODE`]; nothing outside tests.
#[cfg_attr(windows, allow(dead_code, reason = "only the Unix write reads a mode"))]
pub(crate) fn before_mode() {
    #[cfg(test)]
    BEFORE_MODE.with(|hook| {
        if let Some(hook) = hook.borrow_mut().take() {
            hook();
        }
    });
}

/// The test hook of [`BEFORE_RENAME`]; nothing outside tests.
pub(crate) fn before_rename() {
    #[cfg(test)]
    BEFORE_RENAME.with(|hook| {
        if let Some(hook) = hook.borrow_mut().take() {
            hook();
        }
    });
}

/// The test hook of [`BEFORE_REOPEN`]; nothing outside tests.
#[cfg_attr(unix, allow(dead_code, reason = "only the Windows reopen calls it"))]
pub(crate) fn before_reopen() {
    #[cfg(test)]
    BEFORE_REOPEN.with(|hook| {
        if let Some(hook) = hook.borrow_mut().take() {
            hook();
        }
    });
}

/// The test hook of [`BEFORE_LAND`]; nothing outside tests.
pub(crate) fn before_land() {
    #[cfg(test)]
    BEFORE_LAND.with(|hook| {
        if let Some(hook) = hook.borrow_mut().take() {
            hook();
        }
    });
}

/// The test hook of [`TEMP_CREATED`]; nothing outside tests.
pub(crate) fn temp_created() {
    #[cfg(test)]
    TEMP_CREATED.with(|hook| {
        if let Some(hook) = hook.borrow_mut().take() {
            hook();
        }
    });
}
