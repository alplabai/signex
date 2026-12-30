//! The recovery folder, reached through the root the store holds, or by its
//! path where the volume keeps no identity to hold it by (as
//! `file_by_path.rs` does for one file). Every step names a file by its name
//! alone.

use std::ffi::OsString;
use std::fs::{Metadata, OpenOptions};
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use signex_io::Failure;
use signex_io_platform_fs::{
    ConfineError, Landing, Links, RenameLanding, Root, Unwritten, Written,
};
use signex_types::atomic_io::{ReadOnlyTarget, atomic_write};

/// Why a step on a file failed: its class, and the platform's own words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Why {
    pub(super) kind: io::ErrorKind,
    pub(super) text: String,
}

/// The platform's codes for "nothing there" and "something there", for a
/// refusal that carries no platform error of its own.
const NOTHING_THERE: i32 = 2;
const SOMETHING_THERE: i32 = if cfg!(windows) { 183 } else { 17 };

/// Its code for a file read, or replaced, where a folder is.
const IS_A_FOLDER: i32 = if cfg!(windows) { 5 } else { 21 };

impl From<io::Error> for Why {
    fn from(error: io::Error) -> Self {
        Self {
            kind: error.kind(),
            text: error.to_string(),
        }
    }
}

impl From<ConfineError> for Why {
    fn from(error: ConfineError) -> Self {
        match error {
            ConfineError::NotFound | ConfineError::MissingParentDir => {
                io::Error::from_raw_os_error(NOTHING_THERE).into()
            }
            ConfineError::AlreadyExists => io::Error::from_raw_os_error(SOMETHING_THERE).into(),
            ConfineError::ReadOnly(cause)
            | ConfineError::PermissionNeeded(cause)
            | ConfineError::PermissionsNotKept(cause)
            | ConfineError::Busy(cause)
            | ConfineError::Unavailable(cause)
            | ConfineError::WriteUnconfirmed(cause)
            | ConfineError::Io(cause) => cause.into(),
            other => Self::other(other.to_string()),
        }
    }
}

impl From<Failure> for Why {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::PermissionNeeded(why) | Failure::ReadOnly(why) | Failure::Io(why) => {
                Self::other(why)
            }
            Failure::RefusedReference => Self::other(ConfineError::Outside.to_string()),
            other => Self::other(format!("{other:?}")),
        }
    }
}

impl Why {
    pub(super) fn other(text: String) -> Self {
        Self {
            kind: io::ErrorKind::Other,
            text,
        }
    }

    pub(super) fn is_missing(&self) -> bool {
        self.kind == io::ErrorKind::NotFound
    }

    pub(super) fn is_taken(&self) -> bool {
        self.kind == io::ErrorKind::AlreadyExists
    }
}

/// How a move keeps its target free on a volume with no rename that refuses
/// a taken name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Guard {
    /// Look, then rename: an empty file is never left at a copy's own name.
    Look,
    /// Claim the name with an empty file first, so two processes never take
    /// one set-aside name.
    Claim,
}

/// The recovery folder.
#[derive(Debug, Clone)]
pub(super) enum Folder {
    Held(Arc<Root>),
    /// On a volume without identities, and a folder that is not there:
    /// nothing is found in that one.
    ByPath(PathBuf),
}

impl Folder {
    fn dir(&self) -> &Path {
        match self {
            Self::Held(root) => root.path(),
            Self::ByPath(dir) => dir,
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir().join(name)
    }

    /// Whether a file is at `name`, a link followed.
    pub(super) fn is_file(&self, name: &str) -> bool {
        self.in_place().is_ok() && self.path(name).is_file()
    }

    /// Whether `name` is itself a link, wherever it leads.
    fn is_link(&self, name: &str) -> bool {
        std::fs::symlink_metadata(self.path(name)).is_ok_and(|at| at.is_symlink())
    }

    /// Whether anything is at `name`; what cannot be looked at counts.
    fn is_taken(&self, name: &str) -> bool {
        let there = std::fs::symlink_metadata(self.path(name));
        !matches!(there, Err(error) if error.kind() == io::ErrorKind::NotFound)
    }

    /// What the volume says of the file at `name`, a link followed.
    pub(super) fn metadata(&self, name: &str) -> Result<Metadata, Why> {
        self.in_place()?;
        Ok(std::fs::metadata(self.path(name))?)
    }

    /// When the file at `name` was last written.
    pub(super) fn written(&self, name: &str) -> Result<SystemTime, Why> {
        Ok(self.metadata(name)?.modified()?)
    }

    pub(super) fn read(&self, name: &str) -> Result<Vec<u8>, Why> {
        let path = self.path(name);
        match self {
            Self::Held(root) => {
                let mut file = root
                    .open_read(&path)
                    .map_err(|error| self.not_a_file(name, error))?;
                let mut bytes = Vec::new();
                file.read_to_end(&mut bytes)?;
                Ok(bytes)
            }
            Self::ByPath(_) => Ok(std::fs::read(path)?),
        }
    }

    /// Why `name` could not be read or replaced; where a folder is, in the
    /// platform's words for it.
    fn not_a_file(&self, name: &str, error: ConfineError) -> Why {
        match error {
            ConfineError::NotAFile if self.path(name).is_dir() => {
                io::Error::from_raw_os_error(IS_A_FOLDER).into()
            }
            other => other.into(),
        }
    }

    /// Why `name` was not written. A file marked read-only is refused in the
    /// words of a write by path.
    fn not_written(&self, name: &str, error: ConfineError) -> Why {
        match error {
            ConfineError::ReadOnly(cause) if cause.raw_os_error().is_none() => Why {
                kind: cause.kind(),
                text: ReadOnlyTarget {
                    file_name: name.to_string(),
                }
                .to_string(),
            },
            other => self.not_a_file(name, other),
        }
    }

    /// Put `bytes` at `name`, whole or not at all.
    pub(super) fn write(&self, name: &str, bytes: &[u8]) -> Result<(), Why> {
        match self {
            Self::Held(root) => match self.write_held(root, name, bytes) {
                Err(refused) => self.write_again(root, name, bytes, refused),
                Ok(()) => Ok(()),
            },
            Self::ByPath(_) => Ok(atomic_write(&self.path(name), bytes)?),
        }
    }

    fn write_held(&self, root: &Root, name: &str, bytes: &[u8]) -> Result<(), ConfineError> {
        let path = self.path(name);
        let landing = Landing::ReplaceWhereModesAreFixed;
        let written = root
            .write(&path, bytes, landing, Links::Refuse)
            .map_err(|unwritten| log_unwritten(&path, unwritten))?;
        log_written(&path, &written);
        Ok(())
    }

    /// The one more try after `refused`. A link at the name gives way, never
    /// what it leads to. Where the permissions of the older copy cannot be
    /// kept the copy is written as by path, since a copy with other
    /// permissions is better than none.
    pub(super) fn write_again(
        &self,
        root: &Root,
        name: &str,
        bytes: &[u8],
        refused: ConfineError,
    ) -> Result<(), Why> {
        match refused {
            ConfineError::Link if self.is_link(name) => {
                self.remove(name)?;
                (self.write_held(root, name, bytes)).map_err(|error| self.not_written(name, error))
            }
            ConfineError::PermissionsNotKept(_) => {
                self.in_place()?;
                Ok(atomic_write(&self.path(name), bytes)?)
            }
            other => Err(self.not_written(name, other)),
        }
    }

    /// Remove the file at `name`, one that cannot be read included, and a
    /// link itself, never what it leads to; already gone is done.
    pub(super) fn remove(&self, name: &str) -> Result<(), Why> {
        match self.in_place() {
            Err(why) if why.is_missing() => return Ok(()),
            there => there?,
        }
        match std::fs::remove_file(self.path(name)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
            Ok(()) | Err(_) => Ok(()),
        }
    }

    /// Whether the held folder is still the one at its path.
    fn in_place(&self) -> Result<(), Why> {
        match self {
            Self::Held(root) => Ok(root.probe(root.path()).map(drop)?),
            Self::ByPath(_) => Ok(()),
        }
    }

    /// Remove the file at `name` while it holds `bytes`: whether nothing is
    /// left there. The held folder refuses a link and a file with a second
    /// name; there the name alone goes, as by path.
    pub(super) fn remove_same(&self, name: &str, bytes: &[u8]) -> Result<bool, Why> {
        if let Self::Held(root) = self {
            let is_same = |found: &[u8]| found == bytes;
            match root.remove_file_if(&self.path(name), u64::MAX, is_same) {
                Err(ConfineError::Link) => {}
                removed => return Ok(removed? || !self.is_taken(name)),
            }
        }
        match self.read(name) {
            Ok(found) if found != bytes => Ok(false),
            Err(why) if !why.is_missing() => Err(why),
            Ok(_) | Err(_) => self.remove(name).map(|()| true),
        }
    }

    /// Move the file `from` to `to`, never replacing what is there: the error
    /// is `AlreadyExists` then, and `NotFound` when `from` is gone. A link is
    /// moved itself. The answer says why the old name stayed beside the new
    /// one, when it did.
    pub(super) fn move_new(&self, from: &str, to: &str, guard: Guard) -> Result<Option<Why>, Why> {
        let Self::Held(root) = self else {
            return self.move_by_link(from, to, guard);
        };
        let (old, new) = (self.path(from), self.path(to));
        match root.rename(&old, &new, RenameLanding::NoReplace) {
            Ok(written) => {
                log_written(&new, &written);
                Ok(None)
            }
            Err(ConfineError::NoReplaceUnsupported) => self.move_guarded(from, to, guard),
            Err(ConfineError::Link) if self.is_link(from) => self.move_guarded(from, to, guard),
            // A folder or a link at the target takes the name too.
            Err(ConfineError::NotAFile | ConfineError::Link)
                if self.is_file(from) && self.is_taken(to) =>
            {
                Err(ConfineError::AlreadyExists.into())
            }
            Err(ConfineError::Io(error)) if self.is_same_file(from, to) => Ok(Some(error.into())),
            Err(error) => Err(error.into()),
        }
    }

    /// The move by path: a second name first, which never replaces, then the
    /// old one goes; when it cannot, the new name is taken back.
    fn move_by_link(&self, from: &str, to: &str, guard: Guard) -> Result<Option<Why>, Why> {
        let (old, new) = (self.path(from), self.path(to));
        match std::fs::hard_link(&old, &new) {
            Ok(()) => {}
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::AlreadyExists | io::ErrorKind::NotFound
                ) =>
            {
                return Err(error.into());
            }
            Err(_) => return self.move_guarded(from, to, guard),
        }
        if let Err(error) = std::fs::remove_file(&old) {
            if std::fs::remove_file(&new).is_ok() {
                return Err(error.into());
            }
            // Neither name could go: the next move of the copy drops one.
            return Ok(Some(error.into()));
        }
        Ok(None)
    }

    /// The move where neither a rename that refuses a taken name nor a hard
    /// link is to be had, and that of a link.
    fn move_guarded(&self, from: &str, to: &str, guard: Guard) -> Result<Option<Why>, Why> {
        let target = self.path(to);
        match guard {
            Guard::Look if self.is_taken(to) => return Err(ConfineError::AlreadyExists.into()),
            Guard::Look => {}
            Guard::Claim => {
                drop(
                    OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&target)?,
                );
            }
        }
        let moved = self.rename_over(from, to);
        if moved.is_err()
            && guard == Guard::Claim
            && let Err(error) = std::fs::remove_file(&target)
        {
            tracing::warn!(claim = %target.display(), "an empty set-aside name was left: {error}");
        }
        moved.map(|()| None)
    }

    /// The held folder renames no link, so that one goes by path.
    fn rename_over(&self, from: &str, to: &str) -> Result<(), Why> {
        let (old, new) = (self.path(from), self.path(to));
        match self {
            Self::Held(root) if !self.is_link(from) => {
                let written = root.rename(&old, &new, RenameLanding::Replace)?;
                log_written(&new, &written);
                Ok(())
            }
            Self::Held(_) | Self::ByPath(_) => {
                self.in_place()?;
                Ok(std::fs::rename(old, new)?)
            }
        }
    }

    /// Whether `one` and `other` are two names of one file (a move that
    /// stopped between its two steps); `false` when that cannot be told, and
    /// when `other` is a link, which holds nothing once `one` is gone.
    pub(super) fn is_same_file(&self, one: &str, other: &str) -> bool {
        if self.is_link(other) {
            return false;
        }
        let handle = |name: &str| -> Result<same_file::Handle, Why> {
            let path = self.path(name);
            Ok(match self {
                Self::Held(root) => same_file::Handle::from_file(root.open_read(&path)?)?,
                Self::ByPath(_) => same_file::Handle::from_path(path)?,
            })
        };
        matches!((handle(one), handle(other)), (Ok(one), Ok(other)) if one == other)
    }

    /// What is in the folder.
    pub(super) fn listed(&self) -> Result<Listed, Why> {
        self.in_place()?;
        let entries = std::fs::read_dir(self.dir())?;
        Ok(Listed::of(
            entries.map(|entry| entry.map(|entry| entry.file_name())),
        ))
    }
}

/// A listing of the folder. An entry that cannot be read ends nothing: the
/// others are still found.
#[derive(Debug, Default)]
pub(super) struct Listed {
    pub(super) names: Vec<String>,
    /// Why each entry that has no name here could not be read.
    pub(super) unread: Vec<Why>,
}

impl Listed {
    /// A name that is not UTF-8 is none of the store's.
    pub(super) fn of(entries: impl Iterator<Item = io::Result<OsString>>) -> Self {
        let mut listed = Self::default();
        for entry in entries {
            match entry {
                Ok(name) => listed.names.extend(name.into_string().ok()),
                Err(error) => listed.unread.push(error.into()),
            }
        }
        listed
    }

    /// Only the names that end in `.extension`.
    pub(super) fn with(mut self, extension: &str) -> Self {
        self.names.retain(|name| {
            Path::new(name)
                .extension()
                .is_some_and(|found| found == extension)
        });
        self
    }
}

/// What failed or went another way after a file landed.
fn log_written(path: &Path, written: &Written) {
    for note in &written.notes {
        tracing::warn!(file = %path.display(), "after the recovery file landed: {note}");
    }
    for warning in &written.warnings {
        tracing::warn!(file = %path.display(), "{warning}");
    }
}

fn log_unwritten(path: &Path, unwritten: Unwritten) -> ConfineError {
    for note in &unwritten.notes {
        tracing::warn!(file = %path.display(), "cleanup after a refused write: {note}");
    }
    unwritten.cause
}
