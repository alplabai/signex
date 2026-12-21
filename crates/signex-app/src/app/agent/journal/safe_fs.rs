//! How the journal reader touches the disk (#2253): the `.signex/` folder
//! opened without following a link, and a journal file opened relative to
//! that handle and refused unless it is a plain file with one link. A planted
//! link, device or hard link is a refusal that is reported, never a read
//! through it. Read-only: every journal write goes through the
//! `JournalSink` adapter (IO grant series S4); the reads move in a later
//! slice. See `docs/AGENT_JOURNALS.md`, "Append".

use std::fs::File;
use std::path::{Path, PathBuf};

/// An opened `.signex/` folder: the one seam every journal read goes through.
pub(crate) struct SignexDir {
    /// The folder as a path, for messages (and, off Unix, to open files).
    path: PathBuf,
    /// Unix: the folder itself, opened `O_DIRECTORY | O_NOFOLLOW`.
    #[cfg(unix)]
    handle: File,
    /// Windows: the folder's final path as the system resolved it, which every
    /// opened file must lie under.
    #[cfg(windows)]
    resolved: PathBuf,
    /// Windows: the folder's own handle, held for as long as this value lives
    /// and opened without `FILE_SHARE_DELETE`, so the folder cannot be renamed
    /// or replaced (by a junction, say) while it is held. Windows has no
    /// `openat`; this plus the final-path check on every file opened is the
    /// equivalent.
    #[cfg(windows)]
    _folder: File,
}

impl SignexDir {
    /// The folder at `folder` (a `.signex`), `Ok(None)` when it is not there.
    pub(crate) fn open_folder(folder: &Path) -> Result<Option<Self>, String> {
        imp::open_folder(folder)
    }

    /// Open `name` to read; `Ok(None)` when it is not there.
    pub(crate) fn read_file(&self, name: &str) -> Result<Option<File>, String> {
        match imp::open_file(self, name) {
            Ok(file) => self.require_plain(&file, name).map(|()| Some(file)),
            Err(_) if !imp::exists(self, name) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Refuse a handle that is not a plain file with one link (a link opened
    /// as itself on Windows, a directory, a pipe, a device or a hard link to
    /// a file that lives somewhere else).
    fn require_plain(&self, file: &File, name: &str) -> Result<(), String> {
        let shown = self.path.join(name);
        let meta = file
            .metadata()
            .map_err(|error| format!("cannot look at {}: {error}", shown.display()))?;
        if !meta.is_file() || meta.file_type().is_symlink() {
            return Err(format!(
                "{} is not a regular file; it was not written",
                shown.display()
            ));
        }
        let links = imp::link_count(file, &meta)
            .map_err(|error| format!("cannot look at {}: {error}", shown.display()))?;
        if links != 1 {
            return Err(format!(
                "{} has {links} links, not one; it was not written",
                shown.display()
            ));
        }
        imp::check_inside(self, file)
            .map_err(|why| format!("{}: {why}; it was not written", shown.display()))
    }
}

#[cfg(unix)]
mod imp {
    use std::ffi::CString;
    use std::fs::File;
    use std::os::fd::{AsRawFd as _, FromRawFd as _};
    use std::os::unix::fs::MetadataExt as _;
    use std::path::Path;

    use super::SignexDir;

    fn c_string(text: &str) -> std::io::Result<CString> {
        CString::new(text)
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "a NUL in a name"))
    }

    pub(super) fn open_folder(folder: &Path) -> Result<Option<SignexDir>, String> {
        use std::os::unix::ffi::OsStrExt as _;
        let c = CString::new(folder.as_os_str().as_bytes())
            .map_err(|_| format!("{} has a NUL in it", folder.display()))?;
        let flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
        // SAFETY: `c` is a valid NUL-terminated path that outlives the call.
        let fd = unsafe { libc::open(c.as_ptr(), flags) };
        if fd < 0 {
            let error = std::io::Error::last_os_error();
            return match error.raw_os_error() {
                Some(libc::ENOENT) => Ok(None),
                Some(libc::ELOOP | libc::ENOTDIR) => Err(format!(
                    "{} is a link or not a folder; no agent journal was written",
                    folder.display()
                )),
                _ => Err(format!("cannot open {}: {error}", folder.display())),
            };
        }
        // SAFETY: `fd` was just returned by `open` and is owned by nothing else.
        let handle = unsafe { File::from_raw_fd(fd) };
        Ok(Some(SignexDir {
            path: folder.to_path_buf(),
            handle,
        }))
    }

    pub(super) fn open_file(dir: &SignexDir, name: &str) -> Result<File, String> {
        let shown = dir.path.join(name);
        let fail = |error: std::io::Error| format!("cannot open {}: {error}", shown.display());
        let c = c_string(name).map_err(fail)?;
        let flags = libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC;
        crate::app::handle_fs::openat(&dir.handle, &c, flags, 0o600).map_err(fail)
    }

    pub(super) fn exists(dir: &SignexDir, name: &str) -> bool {
        let Ok(c) = c_string(name) else {
            return false;
        };
        // SAFETY: a zeroed `stat` is a valid out-parameter; the handle is open
        // and `c` is a valid C string.
        let mut stat: libc::stat = unsafe { std::mem::zeroed() };
        let found = unsafe {
            libc::fstatat(
                dir.handle.as_raw_fd(),
                c.as_ptr(),
                &raw mut stat,
                libc::AT_SYMLINK_NOFOLLOW,
            )
        };
        found == 0
    }

    pub(super) fn link_count(_file: &File, meta: &std::fs::Metadata) -> std::io::Result<u64> {
        Ok(meta.nlink())
    }

    /// Opened through the folder handle, a file cannot lie outside it.
    pub(super) fn check_inside(_dir: &SignexDir, _file: &File) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(windows)]
mod imp {
    use std::fs::{File, OpenOptions};
    use std::os::windows::fs::OpenOptionsExt as _;
    use std::path::Path;

    use crate::app::handle_fs::windows::{
        BACKUP_SEMANTICS, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_SHARE_READ,
        FILE_SHARE_WRITE, OPEN_REPARSE_POINT, final_path, information,
    };

    use super::SignexDir;

    pub(super) fn open_folder(folder: &Path) -> Result<Option<SignexDir>, String> {
        let meta = match std::fs::symlink_metadata(folder) {
            Ok(meta) => meta,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("cannot look at {}: {error}", folder.display())),
        };
        if !meta.file_type().is_dir() {
            return Err(format!(
                "{} is a link or not a folder; no agent journal was written",
                folder.display()
            ));
        }
        // No `FILE_SHARE_DELETE`: while this handle is held the folder cannot
        // be renamed or replaced.
        let handle = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT)
            .open(folder)
            .map_err(|error| format!("cannot open {}: {error}", folder.display()))?;
        // The handle's own attributes: a folder, and not a reparse point (a
        // junction or symlink swapped in after the check above).
        let attributes = information(&handle)
            .map_err(|error| format!("cannot look at {}: {error}", folder.display()))?
            .dwFileAttributes;
        if attributes & FILE_ATTRIBUTE_DIRECTORY == 0
            || attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
        {
            return Err(format!(
                "{} is a link or not a folder; no agent journal was written",
                folder.display()
            ));
        }
        let resolved = final_path(&handle)
            .map_err(|error| format!("cannot resolve {}: {error}", folder.display()))?;
        Ok(Some(SignexDir {
            path: folder.to_path_buf(),
            resolved,
            _folder: handle,
        }))
    }

    pub(super) fn open_file(dir: &SignexDir, name: &str) -> Result<File, String> {
        let path = dir.path.join(name);
        OpenOptions::new()
            .read(true)
            .custom_flags(OPEN_REPARSE_POINT)
            .open(&path)
            .map_err(|error| format!("cannot open {}: {error}", path.display()))
    }

    pub(super) fn exists(dir: &SignexDir, name: &str) -> bool {
        std::fs::symlink_metadata(dir.path.join(name)).is_ok()
    }

    pub(super) fn link_count(file: &File, _meta: &std::fs::Metadata) -> std::io::Result<u64> {
        information(file).map(|info| u64::from(info.nNumberOfLinks))
    }

    /// The opened file must resolve to a path under the folder as it was
    /// resolved when it was opened: a folder or file swapped for a link after
    /// that lands elsewhere and is refused.
    pub(super) fn check_inside(dir: &SignexDir, file: &File) -> Result<(), String> {
        let resolved = final_path(file).map_err(|error| error.to_string())?;
        if resolved.starts_with(&dir.resolved) {
            Ok(())
        } else {
            Err(format!(
                "it resolves to {}, outside {}",
                resolved.display(),
                dir.resolved.display()
            ))
        }
    }
}
