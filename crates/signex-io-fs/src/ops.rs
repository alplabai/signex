//! The operations: read a file under a cap, list a folder, write atomically,
//! make a path absolute, and tell whether a path leaves a folder by a link.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::error::FsError;

/// The bytes of the regular file at `path`, refusing one larger than
/// `max_bytes`.
///
/// A folder, a device or a pipe is refused before it is opened, so a pipe
/// named like a sheet cannot block the read. The cap is enforced on the bytes
/// actually read, not on the size the file system reported first, so a file
/// that grows between the two checks is still refused.
pub fn read_capped(path: &Path, max_bytes: u64) -> Result<Vec<u8>, FsError> {
    let meta = std::fs::metadata(path).map_err(|e| FsError::from_io(path, e))?;
    if !meta.is_file() {
        return Err(FsError::NotAFile(path.to_path_buf()));
    }
    let file = File::open(path).map_err(|e| FsError::from_io(path, e))?;
    let mut bytes = Vec::new();
    // One byte past the cap: reading it proves the file is over.
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|e| FsError::from_io(path, e))?;
    if bytes.len() as u64 > max_bytes {
        return Err(FsError::TooLarge {
            path: path.to_path_buf(),
            max_bytes,
        });
    }
    Ok(bytes)
}

/// The entries of the folder `dir` (files and folders alike) as full paths,
/// sorted by path so the order does not depend on the file system.
pub fn list_dir(dir: &Path) -> Result<Vec<PathBuf>, FsError> {
    let entries = std::fs::read_dir(dir).map_err(|e| FsError::from_io(dir, e))?;
    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| FsError::from_io(dir, e))?;
        paths.push(entry.path());
    }
    paths.sort();
    Ok(paths)
}

/// Write `bytes` to `path` so a reader sees the old file or the new one,
/// never a half-written one.
///
/// This is `signex_types::atomic_io::atomic_write` (temp file, flush, rename;
/// a missing parent folder is created; a read-only target is refused and left
/// untouched), not a second implementation of it.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), FsError> {
    signex_types::atomic_io::atomic_write(path, bytes).map_err(|source| FsError::Io {
        path: path.to_path_buf(),
        source,
    })
}

/// Whether reaching `path` would leave the project folder `root` through a
/// symlink: the nearest ancestor of `path` that exists, with links resolved,
/// must stay inside `root` with links resolved. The same rule the GUI applies
/// before it reads or writes a project file. A `root` that cannot be resolved
/// is not an escape (nothing is there to read either).
pub fn escapes_through_symlink(root: &Path, path: &Path) -> bool {
    let Ok(real_root) = root.canonicalize() else {
        return false;
    };
    path.ancestors()
        .find(|ancestor| ancestor.exists())
        .and_then(|ancestor| ancestor.canonicalize().ok())
        .is_some_and(|real| !real.starts_with(&real_root))
}

/// `path` made absolute against the working directory. The file system is not
/// consulted for the path itself: it need not exist.
pub fn absolute(path: &Path) -> Result<PathBuf, FsError> {
    std::path::absolute(path).map_err(|source| FsError::Io {
        path: path.to_path_buf(),
        source,
    })
}
