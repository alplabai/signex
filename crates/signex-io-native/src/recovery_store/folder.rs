//! The recovery folder, reached through the root the store holds, or by its
//! path where the volume keeps no identity to hold it by (as
//! `file_by_path.rs` does for one file). Every step names a file by its name
//! alone.

use std::ffi::OsString;
use std::fs::OpenOptions;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use signex_io::Failure;
use signex_io_platform_fs::{
    ConfineError, Landing, Links, PlaceKind, RenameLanding, Root, Unwritten, Written,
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
        match self {
            Self::Held(root) => {
                (root.probe(&self.path(name))).is_ok_and(|at| at.kind == PlaceKind::File)
            }
            Self::ByPath(_) => self.path(name).is_file(),
        }
    }

    /// Whether anything is at `name`; what cannot be looked at counts.
    pub(super) fn is_taken(&self, name: &str) -> bool {
        let there = std::fs::symlink_metadata(self.path(name));
        !matches!(there, Err(error) if error.kind() == io::ErrorKind::NotFound)
    }

    /// When the file at `name` was last written.
    pub(super) fn written(&self, name: &str) -> Result<SystemTime, Why> {
        let path = self.path(name);
        if let Self::Held(root) = self
            && root.probe(&path)?.kind == PlaceKind::Nothing
        {
            return Err(ConfineError::NotFound.into());
        }
        Ok(std::fs::metadata(path)?.modified()?)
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
        let path = self.path(name);
        match self {
            Self::Held(root) => {
                let landing = Landing::ReplaceWhereModesAreFixed;
                match root.write(&path, bytes, landing, Links::Refuse) {
                    Ok(written) => {
                        log_written(&path, &written);
                        Ok(())
                    }
                    Err(unwritten) => Err(self.not_written(name, log_unwritten(&path, unwritten))),
                }
            }
            Self::ByPath(_) => Ok(atomic_write(&path, bytes)?),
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
    /// left there.
    pub(super) fn remove_same(&self, name: &str, bytes: &[u8]) -> Result<bool, Why> {
        match self {
            Self::Held(root) => {
                let is_same = |found: &[u8]| found == bytes;
                let removed = root.remove_file_if(&self.path(name), u64::MAX, is_same)?;
                Ok(removed || !self.is_taken(name))
            }
            Self::ByPath(_) => match self.read(name) {
                Ok(found) if found != bytes => Ok(false),
                Err(why) if !why.is_missing() => Err(why),
                Ok(_) | Err(_) => self.remove(name).map(|()| true),
            },
        }
    }

    /// Move the file `from` to `to`, never replacing what is there: the error
    /// is `AlreadyExists` then, and `NotFound` when `from` is gone.
    pub(super) fn move_new(&self, from: &str, to: &str, guard: Guard) -> Result<(), Why> {
        match self {
            Self::Held(root) => {
                let (old, new) = (self.path(from), self.path(to));
                match root.rename(&old, &new, RenameLanding::NoReplace) {
                    Ok(written) => {
                        log_written(&new, &written);
                        Ok(())
                    }
                    Err(ConfineError::NoReplaceUnsupported) => self.move_guarded(from, to, guard),
                    // A folder or a link at the target takes the name too.
                    Err(ConfineError::NotAFile | ConfineError::Link)
                        if self.is_file(from) && self.is_taken(to) =>
                    {
                        Err(ConfineError::AlreadyExists.into())
                    }
                    Err(error) => Err(error.into()),
                }
            }
            Self::ByPath(_) => self.move_by_link(from, to, guard),
        }
    }

    /// The move by path: a second name first, which never replaces, then the
    /// old one goes; when it cannot, the new name is taken back.
    fn move_by_link(&self, from: &str, to: &str, guard: Guard) -> Result<(), Why> {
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
            // Neither name could go: the copy is under both, and the next
            // move of it drops the second one.
            tracing::warn!(from = %old.display(), to = %new.display(), "a recovery copy has two names: {error}");
        }
        Ok(())
    }

    /// The move where neither a rename that refuses a taken name nor a hard
    /// link is to be had.
    fn move_guarded(&self, from: &str, to: &str, guard: Guard) -> Result<(), Why> {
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
        moved
    }

    fn rename_over(&self, from: &str, to: &str) -> Result<(), Why> {
        let (old, new) = (self.path(from), self.path(to));
        match self {
            Self::Held(root) => {
                let written = root.rename(&old, &new, RenameLanding::Replace)?;
                log_written(&new, &written);
                Ok(())
            }
            Self::ByPath(_) => Ok(std::fs::rename(old, new)?),
        }
    }

    /// Whether `one` and `other` are two names of one file (a move that
    /// stopped between its two steps); `false` when that cannot be told.
    pub(super) fn is_same_file(&self, one: &str, other: &str) -> bool {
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
