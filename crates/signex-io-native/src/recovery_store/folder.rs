//! The recovery folder, reached through the root the store holds, or by its
//! path where the volume keeps no identity to hold it by (as
//! `file_by_path.rs` does for one file). Every step names a file by its name
//! alone.

use std::fs::OpenOptions;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use signex_io::Failure;
use signex_io_platform_fs::{
    ConfineError, Landing, Links, PlaceKind, RenameLanding, Root, Unwritten, Written,
};
use signex_types::atomic_io::atomic_write;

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

/// Its codes for a file read, or removed, where a folder is.
const FOLDER_READ: i32 = if cfg!(windows) { 5 } else { 21 };
const FOLDER_REMOVED: i32 = if cfg!(target_os = "macos") {
    1
} else {
    FOLDER_READ
};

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
                    .map_err(|error| self.not_a_file(name, error, FOLDER_READ))?;
                let mut bytes = Vec::new();
                file.read_to_end(&mut bytes)?;
                Ok(bytes)
            }
            Self::ByPath(_) => Ok(std::fs::read(path)?),
        }
    }

    /// Why a step on `name` failed; where a folder is, in the platform's
    /// words for `on_folder`.
    fn not_a_file(&self, name: &str, error: ConfineError, on_folder: i32) -> Why {
        match error {
            ConfineError::NotAFile if self.path(name).is_dir() => {
                io::Error::from_raw_os_error(on_folder).into()
            }
            other => other.into(),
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
                    Err(unwritten) => Err(log_unwritten(&path, unwritten).into()),
                }
            }
            Self::ByPath(_) => Ok(atomic_write(&path, bytes)?),
        }
    }

    /// Remove the file at `name`; already gone is done.
    pub(super) fn remove(&self, name: &str) -> Result<(), Why> {
        let path = self.path(name);
        match self {
            Self::Held(root) => match root.remove_file_if(&path, u64::MAX, |_| true) {
                Ok(_) | Err(ConfineError::MissingParentDir) => Ok(()),
                Err(error) => Err(self.not_a_file(name, error, FOLDER_REMOVED)),
            },
            Self::ByPath(_) => match std::fs::remove_file(path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
                Ok(()) | Err(_) => Ok(()),
            },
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

    /// The names in the folder. One that is not UTF-8 is none of the
    /// store's.
    pub(super) fn names(&self) -> Result<Vec<String>, Why> {
        let names: Vec<_> = match self {
            Self::Held(root) => (root.list(root.path())?.into_iter())
                .map(|(name, _)| name)
                .collect(),
            Self::ByPath(dir) => std::fs::read_dir(dir)?
                .map(|entry| entry.map(|entry| entry.file_name()))
                .collect::<io::Result<_>>()?,
        };
        Ok(names
            .into_iter()
            .filter_map(|name| name.into_string().ok())
            .collect())
    }

    /// The names in the folder that end in `.extension`.
    pub(super) fn names_with(&self, extension: &str) -> Result<Vec<String>, Why> {
        let ends = |name: &String| {
            Path::new(name)
                .extension()
                .is_some_and(|found| found == extension)
        };
        Ok(self.names()?.into_iter().filter(ends).collect())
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
