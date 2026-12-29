//! The file mechanisms past a whole read and a crash-safe write: the head of
//! a file read up to a cap, an append, and a rename inside the root. Each
//! decides on the folder handles held below the root, as [`Root::write`]
//! does.

use std::io::{self, Read as _, Write as _};
use std::path::Path;

use crate::ConfineError;
use crate::imp;
use crate::root::{Entry, Parent, Root, Written, before_rename, require_plain_names};

/// Why a file is opened to write: appended to, or held for its lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WriteOpen {
    /// Append only, shared for reading.
    Append,
    /// Read and write, shared with every other opener, for a lock.
    Lock,
}

/// What a rename does with a file already at its target name; the caller
/// decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenameLanding {
    /// Replace a regular file there (a read-only one is refused, as a write
    /// refuses it).
    Replace,
    /// Only where nothing is: the platform's rename that never replaces
    /// (Linux `renameat2(RENAME_NOREPLACE)`, macOS
    /// `renameatx_np(RENAME_EXCL)`, Windows `FileRenameInformation` without
    /// `ReplaceIfExists`), on Unix without one a hard link and the removal
    /// of the old name; `AlreadyExists` when something is, and
    /// `NoReplaceUnsupported` where the file system has neither.
    NoReplace,
}

impl Root {
    /// Read the first `max_bytes` of the regular file at `path`, opened as
    /// [`Root::open_read`] opens it; a longer file is cut, not refused.
    ///
    /// # Errors
    ///
    /// As [`Root::open_read`].
    pub fn read_head(&self, path: &Path, max_bytes: u64) -> Result<Vec<u8>, ConfineError> {
        let mut bytes = Vec::new();
        self.open_read(path)?
            .take(max_bytes)
            .read_to_end(&mut bytes)
            .map_err(ConfineError::from_io)?;
        Ok(bytes)
    }

    /// Append `bytes` to the regular file at `target`, created owner-only
    /// (Unix `0o600`) when nothing is there, in one write and without a
    /// sync, as a log line is. The folder must exist; a link at the name, or
    /// a file with another name, is refused.
    ///
    /// # Errors
    ///
    /// The bound root no longer at its path, a missing folder, a place
    /// outside the root, a link or anything but a regular file at the name,
    /// or the platform's IO error, all before any byte is written; once the
    /// write began, `WriteUnconfirmed` (a full disk, say): part of the bytes
    /// may already be in the file.
    pub fn append(&self, target: &Path, bytes: &[u8]) -> Result<(), ConfineError> {
        let mut file = self.open_to_write(target, WriteOpen::Append)?;
        // From here on bytes may have landed: a failure is not a refusal.
        file.write_all(bytes)
            .map_err(ConfineError::WriteUnconfirmed)
    }

    /// Open, or create owner-only, the regular file at `path` to take a
    /// lock on it, under [`Root::append`]'s checks. The handle can read and
    /// write at any offset, so an exclusive lock holds on a network file
    /// system too and its holder can keep a small record in it (#4173);
    /// nothing is written through it here, and every reader and writer of
    /// the file shares it.
    ///
    /// # Errors
    ///
    /// As [`Root::append`] before its write.
    pub fn open_lock(&self, path: &Path) -> Result<std::fs::File, ConfineError> {
        self.open_to_write(path, WriteOpen::Lock)
    }

    fn open_to_write(&self, target: &Path, open: WriteOpen) -> Result<std::fs::File, ConfineError> {
        require_plain_names(target)?;
        imp::root_in_place(self)?;
        let Parent { folder, name, held } = self.hold_parent(target)?;
        match imp::entry(&held, name)? {
            Entry::Nothing | Entry::File { .. } => {
                imp::open_to_write(self, &held, &folder, name, open)
            }
            Entry::Link => Err(ConfineError::Link),
            Entry::Other => Err(ConfineError::NotAFile),
        }
    }

    /// Open for reading the regular file at `path` under the checks
    /// [`Root::append`] makes: the folder held below the root, no link at
    /// the name, and the file's only name (a link count of one).
    ///
    /// # Errors
    ///
    /// `NotFound` when nothing is at `path`; `Link` for a link at the name or
    /// a file with another name; otherwise as [`Root::append`].
    pub fn open_read_own(&self, path: &Path) -> Result<std::fs::File, ConfineError> {
        require_plain_names(path)?;
        imp::root_in_place(self)?;
        let Parent { name, held, .. } = self.hold_parent(path)?;
        match imp::entry(&held, name)? {
            Entry::File { .. } => {}
            Entry::Nothing => return Err(ConfineError::NotFound),
            Entry::Link => return Err(ConfineError::Link),
            Entry::Other => return Err(ConfineError::NotAFile),
        }
        let file = imp::open_file(&held, name)?;
        if !file.metadata().map_err(ConfineError::from_io)?.is_file() {
            return Err(ConfineError::NotAFile);
        }
        imp::require_one_link(&file)?;
        Ok(file)
    }

    /// Whether `to` is another spelling of the regular file at `from`, in
    /// the same folder: the same file, and no entry of its own in the
    /// folder's listing. A case-insensitive folder lists only the stored
    /// spelling, while a second hard link is listed under its own name.
    ///
    /// # Errors
    ///
    /// As [`Root::open_read_own`] for either name (a second hard link is not
    /// an error), or a folder that cannot be listed.
    pub fn is_respelled(&self, from: &Path, to: &Path) -> Result<bool, ConfineError> {
        require_plain_names(from)?;
        require_plain_names(to)?;
        imp::root_in_place(self)?;
        let (one, other) = (self.hold_parent(from)?, self.hold_parent(to)?);
        if one.folder != other.folder {
            return Ok(false);
        }
        let file = |at: &Parent<'_>| imp::open_file(&at.held, at.name);
        if imp::identity(&file(&one)?)? != imp::identity(&file(&other)?)? {
            return Ok(false);
        }
        for entry in std::fs::read_dir(&other.folder).map_err(ConfineError::from_io)? {
            if entry.map_err(ConfineError::from_io)?.file_name() == other.name {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Rename the regular file at `from` to `to`, both inside the root, as
    /// `landing` says. The folders must exist; a link at either name is
    /// refused.
    ///
    /// # Errors
    ///
    /// `NotFound` when nothing is at `from`; the bound root no longer at its
    /// path, a missing folder, a place outside the root, a link or anything
    /// but a regular file at either name, a read-only file at `to`,
    /// `AlreadyExists` or `NoReplaceUnsupported` for
    /// [`RenameLanding::NoReplace`], or the platform's IO error.
    /// [`Written::notes`] carries a failed sync of the new name.
    pub fn rename(
        &self,
        from: &Path,
        to: &Path,
        landing: RenameLanding,
    ) -> Result<Written, ConfineError> {
        require_plain_names(from)?;
        require_plain_names(to)?;
        imp::root_in_place(self)?;
        let source = self.hold_parent(from)?;
        match imp::entry(&source.held, source.name)? {
            Entry::File { .. } => {}
            Entry::Nothing => return Err(ConfineError::NotFound),
            Entry::Link => return Err(ConfineError::Link),
            Entry::Other => return Err(ConfineError::NotAFile),
        }
        let target = self.hold_parent(to)?;
        match imp::entry(&target.held, target.name)? {
            Entry::Nothing => {}
            Entry::Link => return Err(ConfineError::Link),
            Entry::Other => return Err(ConfineError::NotAFile),
            _ if landing == RenameLanding::NoReplace => return Err(ConfineError::AlreadyExists),
            Entry::File { read_only: true } => {
                return Err(ConfineError::ReadOnly(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "the file is read-only",
                )));
            }
            Entry::File { read_only: false } => {}
        }
        // Past this point only the platform's rename keeps `NoReplace`.
        before_rename();
        imp::rename(self, &source, &target, landing)
    }
}
