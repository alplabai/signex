//! The operations: read a file under a cap, list a folder, write atomically
//! (replacing, or only a new file), make a path absolute, tell whether a path
//! leaves a folder by a link, and the probes an output job's Package needs
//! (resolve links, exists, is a folder, make a folder).

use std::fs::File;
use std::io::{ErrorKind, Read, Write};
use std::path::{Component, Path, PathBuf};

use crate::error::FsError;

/// The bytes of the regular file at `path`, refusing one larger than
/// `max_bytes`.
///
/// The path is opened once, without blocking on Unix, and the kind is read
/// from the opened handle: a folder, a device or a pipe is refused, also one
/// swapped in after any earlier check, so a pipe named like a sheet cannot
/// block the read. The cap is enforced on the bytes actually read, not on the
/// size the file system reported, so a file that grows meanwhile is still
/// refused.
pub fn read_capped(path: &Path, max_bytes: u64) -> Result<Vec<u8>, FsError> {
    let file = open_nonblocking(path).map_err(|e| refused_open(path, e))?;
    let meta = file.metadata().map_err(|e| FsError::from_io(path, e))?;
    if !meta.is_file() {
        return Err(FsError::NotAFile(path.to_path_buf()));
    }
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

/// Open `path` for reading; on Unix with `O_NONBLOCK`, so opening a FIFO
/// with no writer returns at once instead of waiting for one.
fn open_nonblocking(path: &Path) -> std::io::Result<File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    options.open(path)
}

/// Why the open of `path` failed: a folder (Windows refuses to open one for
/// reading) or another non-file is [`FsError::NotAFile`], not an IO failure.
fn refused_open(path: &Path, error: std::io::Error) -> FsError {
    match std::fs::metadata(path) {
        Ok(meta) if !meta.is_file() => FsError::NotAFile(path.to_path_buf()),
        _ => FsError::from_io(path, error),
    }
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

/// Write `bytes` to `path` only when nothing is there: anything at `path` (a
/// file, a folder, a link, even one to nothing) is
/// [`FsError::AlreadyExists`] and stays as it is, also when it appears while
/// this runs (#3695). A missing parent folder is created.
///
/// The whole content is written to a temp file beside `path` first, which then
/// takes the name in one step that never replaces (a no-replace rename, else a
/// hard link), so `path` is never seen half-written; a failure leaves no temp
/// file. When that step fails for any reason but a taken name, such as a file
/// system that has neither, `signex_types::atomic_io::atomic_write_new` writes
/// it: still exclusive, but `path` can then be seen before its last byte is
/// written.
pub fn write_new(path: &Path, bytes: &[u8]) -> Result<(), FsError> {
    let failed = |source| FsError::Io {
        path: path.to_path_buf(),
        source,
    };
    let dir = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    std::fs::create_dir_all(dir).map_err(failed)?;
    let mut temp = temp_beside(dir).map_err(failed)?;
    temp.write_all(bytes).map_err(failed)?;
    temp.as_file().sync_all().map_err(failed)?;
    if let Err(refused) = temp.persist_noclobber(path) {
        let kind = refused.error.kind();
        // Removes the temp file.
        drop(refused);
        if kind == ErrorKind::AlreadyExists {
            return Err(FsError::AlreadyExists(path.to_path_buf()));
        }
        return signex_types::atomic_io::atomic_write_new(path, bytes)
            .map_err(|source| FsError::from_exclusive(path, source));
    }
    // The new name made durable, as the atomic write does; best effort, the
    // bytes are on disk.
    #[cfg(unix)]
    if let Ok(folder) = File::open(dir) {
        let _ = folder.sync_all();
    }
    Ok(())
}

/// An empty temp file in `dir`, removed when dropped. It becomes an output, so
/// it gets the permissions of any new file, not a temp file's private ones.
fn temp_beside(dir: &Path) -> std::io::Result<tempfile::NamedTempFile> {
    let mut builder = tempfile::Builder::new();
    builder.prefix(".signex-").suffix(".tmp");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // The umask still applies.
        builder.permissions(std::fs::Permissions::from_mode(0o666));
    }
    builder.tempfile_in(dir)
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

/// `path` with every link followed: the nearest part on disk resolved, the
/// parts not made yet after it. `None` when that part does not resolve (a link
/// to nothing) or a part after it is not a plain name. The same rule as the
/// app's Package (`output_job::write::resolved`).
pub fn resolve(path: &Path) -> Option<PathBuf> {
    let nearest = path
        .ancestors()
        .find(|ancestor| std::fs::symlink_metadata(ancestor).is_ok())?;
    let mut at = std::fs::canonicalize(nearest).ok()?;
    for part in path.strip_prefix(nearest).ok()?.components() {
        match part {
            Component::Normal(name) => at.push(name),
            _ => return None,
        }
    }
    Some(at)
}

/// Whether anything is at `path`, a link itself included (a link to nothing
/// is there).
pub fn exists(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// Whether `path` is a folder, or a link to one.
pub fn is_folder(path: &Path) -> bool {
    path.is_dir()
}

/// Make the folder `path` and the folders above it that are missing.
pub fn create_folder(path: &Path) -> Result<(), FsError> {
    std::fs::create_dir_all(path).map_err(|e| FsError::from_io(path, e))
}

/// Make the folder `path`, whose parent is there. Anything already at `path`
/// is [`FsError::AlreadyExists`], so of two callers exactly one makes it.
pub fn create_new_folder(path: &Path) -> Result<(), FsError> {
    std::fs::create_dir(path).map_err(|e| FsError::from_exclusive(path, e))
}
