//! A confined read or write that decides on the handle it opened (#3443).
//!
//! [`super::confined_read`] and `notebook_project::confined_write` check a
//! path; a link or a folder swapped in after that check would redirect a
//! later open by path out of the project. Here the place is checked, then
//! its folder is opened and confirmed inside the project by the opened
//! handle, and the file is opened through that folder handle without
//! following a link at its name. Read and write go through the one
//! [`Checked`] path. See `docs/DESIGN_NOTEBOOK_TAB.md`, "Confined file
//! access".
//!
//! FROZEN (decided 2026-12-17, Hakan): `signex-io-platform-fs` holds the
//! same mechanisms. This copy is never widened in place: no new callers
//! (`scripts/check_confine_freeze.sh`); it is retired by moving its callers
//! behind ports, and deleted when the last one moves. The shared scenarios
//! in `confine_scenarios_tests.rs` run on both until then. See
//! `docs/architecture/confine-freeze.md`.

use std::ffi::{OsStr, OsString};
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(unix)]
#[path = "unix.rs"]
mod imp;
#[cfg(windows)]
#[path = "windows.rs"]
mod imp;
#[cfg(test)]
mod tests;
#[cfg(all(test, unix))]
mod tests_unix;
#[cfg(all(test, windows))]
mod tests_windows;

/// How a write lands at its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Landing {
    /// Replace what is there; missing folders are made
    /// (`atomic_io::atomic_write`).
    Replace,
    /// Replace what is there, in a folder that must exist already
    /// (`atomic_io::atomic_write_existing_dir`).
    ReplaceInExistingFolder,
    /// Only where nothing is: `AlreadyExists` otherwise; missing folders
    /// are made (`path_op_jobs::write_new`).
    New,
}

/// The project folder a confined read or write stays inside.
pub(crate) struct Root {
    /// The folder, links followed.
    path: PathBuf,
    /// Unix: the folder's device and inode, which the opened folder of a
    /// file must reach by walking up.
    #[cfg(unix)]
    id: imp::Identity,
}

impl Root {
    fn open(dir: &Path) -> io::Result<Self> {
        let path = std::fs::canonicalize(dir)?;
        #[cfg(unix)]
        let id = imp::identity(&path)?;
        Ok(Self {
            #[cfg(unix)]
            id,
            path,
        })
    }
}

/// A place found inside the project, not opened yet: its folder (links
/// followed) and its name in that folder.
pub(crate) struct Checked {
    root: Root,
    folder: PathBuf,
    name: OsString,
    /// The path as the caller named it, for messages.
    shown: PathBuf,
}

/// Check the file `path` for a read confined to `dir`: it must resolve,
/// links followed, inside `dir`. A file that is not there fails with
/// `NotFound`.
pub(crate) fn check_read(dir: &Path, path: &Path) -> io::Result<Checked> {
    let root = Root::open(dir)?;
    let resolved = std::fs::canonicalize(path)?;
    let (Some(folder), Some(name)) = (resolved.parent(), resolved.file_name()) else {
        return Err(outside(path));
    };
    checked(root, folder.to_path_buf(), name, path)
}

/// Check `target` for a write confined to `dir`: its folder must exist and
/// resolve, links followed, inside `dir`.
pub(crate) fn check_write(dir: &Path, target: &Path) -> io::Result<Checked> {
    let root = Root::open(dir)?;
    let Some(name) = target.file_name() else {
        return Err(outside(target));
    };
    let parent = match target.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let folder = std::fs::canonicalize(parent)?;
    checked(root, folder, name, target)
}

fn checked(root: Root, folder: PathBuf, name: &OsStr, shown: &Path) -> io::Result<Checked> {
    if !folder.starts_with(&root.path) {
        return Err(outside(shown));
    }
    Ok(Checked {
        root,
        folder,
        name: name.to_os_string(),
        shown: shown.to_path_buf(),
    })
}

impl Checked {
    /// Open the file and read at most `max_bytes` of it. Refused when its
    /// folder, as opened, is not inside the project, when its name is a
    /// link, and when the opened handle is not a regular file or is over
    /// the cap.
    pub(crate) fn read(&self, max_bytes: u64) -> io::Result<Vec<u8>> {
        let folder = imp::open_folder(&self.root, &self.folder).map_err(|e| self.refused(e))?;
        let file = imp::open_file(&folder, &self.name).map_err(|e| self.refused(e))?;
        let meta = file.metadata()?;
        if !meta.is_file() {
            return Err(self.not_a_file());
        }
        if meta.len() > max_bytes {
            return Err(self.too_large(max_bytes));
        }
        // One byte past the cap tells a file that grew from one that fits.
        let mut bytes = Vec::new();
        file.take(max_bytes.saturating_add(1))
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > max_bytes {
            return Err(self.too_large(max_bytes));
        }
        Ok(bytes)
    }

    /// Write `bytes` crash-safely (a temporary file renamed over the name)
    /// into the folder as opened, which must be inside the project. A link
    /// or anything but a regular file at the name is refused, as is a
    /// read-only file; `Landing::New` refuses anything there. An error does
    /// not repeat the target's path: every writer names it in its own
    /// message, as it did for `atomic_io::atomic_write`.
    pub(crate) fn write(&self, bytes: &[u8], landing: Landing) -> io::Result<()> {
        let folder = imp::open_folder(&self.root, &self.folder)?;
        imp::write(&folder, &self.name, bytes, landing == Landing::New)
    }

    /// `error` with the place it was about, unless it already says.
    fn refused(&self, error: io::Error) -> io::Error {
        if error.kind() == io::ErrorKind::Other {
            return error;
        }
        io::Error::new(error.kind(), format!("{}: {error}", self.shown.display()))
    }

    fn not_a_file(&self) -> io::Error {
        io::Error::other(format!(
            "{} is not a regular file; a confined run does not read it",
            self.shown.display()
        ))
    }

    fn too_large(&self, max_bytes: u64) -> io::Error {
        io::Error::other(format!(
            "{} is larger than {max_bytes} bytes; a confined run does not read it",
            self.shown.display()
        ))
    }
}

/// The refusal of a place outside the project folder.
fn outside(path: &Path) -> io::Error {
    io::Error::other(format!(
        "{} is outside the project folder (or a link out of it); a confined run does not use it",
        path.display()
    ))
}

/// The refusal of a link where a file was checked.
fn a_link(name: &OsStr) -> io::Error {
    io::Error::other(format!(
        "{} is a link or changed since it was checked; a confined run does not follow it",
        Path::new(name).display()
    ))
}

/// A name for the temporary file of a write to `name`, unique per call in
/// this process (as `atomic_io` names its own).
fn temp_name(name: &OsStr) -> OsString {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let mut temp = name.to_os_string();
    temp.push(format!(
        ".{}-{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    temp
}

/// How many temporary names a write tries before giving up.
const TEMP_ATTEMPTS: usize = 8;

/// Blocking: read `path`, with `confine` (a headless or agent run, #2172,
/// #3080) only a regular file within the headless cap inside that project
/// folder, decided on the opened handle (#3443). A person's read (`None`)
/// is a plain read.
pub(crate) fn read_file_in(confine: Option<&Path>, path: &Path) -> io::Result<Vec<u8>> {
    let Some(dir) = confine else {
        return std::fs::read(path);
    };
    // The path check says why in the words the confined reads have used;
    // the handle decides.
    super::confined_read(dir, path).map_err(io::Error::other)?;
    check_read(dir, path)?.read(crate::headless::MAX_FILE_BYTES)
}

/// Blocking: write `bytes` to `target` as `landing` says. With `confine`
/// (a headless or agent run) the write lands only inside that project
/// folder, decided on the opened folder handle (#3443); the caller has
/// checked `target` with `notebook_project::confined_write` for the reason
/// it gives. A person's write (`None`) is the plain crash-safe write.
pub(crate) fn write_file_in(
    confine: Option<&Path>,
    target: &Path,
    bytes: &[u8],
    landing: Landing,
) -> io::Result<()> {
    let Some(dir) = confine else {
        return match landing {
            Landing::Replace => signex_types::atomic_io::atomic_write(target, bytes),
            Landing::ReplaceInExistingFolder => {
                signex_types::atomic_io::atomic_write_existing_dir(target, bytes)
            }
            Landing::New => crate::app::path_op_jobs::write_new(target, bytes, true),
        };
    };
    if landing != Landing::ReplaceInExistingFolder
        && let Some(parent) = target.parent()
        && !parent.as_os_str().is_empty()
    {
        // Folders made through a swapped link are empty; nothing is
        // written in them, since the folder handle decides below.
        std::fs::create_dir_all(parent)?;
    }
    check_write(dir, target)?.write(bytes, landing)
}
