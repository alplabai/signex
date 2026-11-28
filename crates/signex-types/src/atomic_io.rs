//! Atomic file write helper used across the workspace (HI-6).
//!
//! Crash-safety contract: a power loss or process crash mid-write
//! leaves the file system in one of two states only — the original
//! file untouched, or the new bytes fully present at the destination.
//! There is no half-written-file outcome.
//!
//! Implementation: write to a `<path>.<pid>-<counter>.tmp` sibling,
//! `fsync` it, then `rename(.tmp, path)`, then `fsync` the parent
//! directory. The pid + per-process counter suffix keeps concurrent
//! writers to the same target from colliding on one temp name (#416);
//! the temp file still lives next to `path`, so the rename stays a
//! same-filesystem atomic-replace.
//! `std::fs::rename` is atomic-replace on every platform we ship —
//! POSIX `rename(2)` by spec, Windows `MoveFileExW` with
//! `MOVEFILE_REPLACE_EXISTING`. A crash between the write and the
//! rename leaves the original at the destination AND a stranded `.tmp`
//! sibling. The name is unique per writer now (#416), so a *crashed*
//! writer's temp is not auto-reclaimed by a later save — harmless
//! clutter, not lost data; every in-process failure path cleans its own
//! temp up.
//!
//! An existing regular file keeps its permissions across the replace (a 0600
//! file stays 0600). That copy is best effort: some filesystems (SMB/CIFS,
//! FUSE, vfat) refuse `chmod`, and a save that worked before must not start
//! failing, so a refusal is logged with `tracing::warn!` and the write goes on.
//!
//! An existing read-only target is refused with [`ReadOnlyTarget`] before
//! anything is written: the temp-then-rename dance only needs the folder to be
//! writable, so without this check it would silently replace a file the user
//! locked on purpose (#1825). The contract is exactly [`std::fs::Permissions::readonly`]
//! on the file at `path`: on Unix no write bit set for anyone (`chmod 444`),
//! on Windows the read-only attribute. A file that merely is not writable by
//! the current user (owned by someone else, ACLs) is NOT covered. Callers recognise the refusal with
//! [`is_read_only_file_refusal`].
//!
//! [`atomic_write_existing_dir`] is the document-save variant (#1827, #1828). It
//! refuses a missing parent folder instead of creating it, and writes through a
//! symlink at `path`: the temp sibling lives in the target's folder and replaces
//! the target, so the link survives and the read-only check above applies to the
//! target. Only a link to a regular file is followed; a dangling link or a link
//! to anything else is refused. Plain [`atomic_write`] never follows a link (its
//! rename replaces the link), because its callers (caches, sidecars, prefs) must
//! not be steered outside their folder by a planted link. See
//! `docs/architecture/external-change.md`.
//!
//! The two `fsync`s are what make the power-loss guarantee real:
//! without fsyncing the temp file before the rename, many filesystems
//! (ext4 `data=writeback`, xfs, apfs) can persist the rename's
//! metadata before the file's data, so a power loss leaves a
//! zero-length or partially-written file at the destination. Fsyncing
//! the temp file forces the bytes down first; fsyncing the parent
//! directory forces the rename itself to be durable.
//!
//! NB: `remove_file → rename` two-step would open a window where a
//! crash between the two calls leaves NO file at the destination and
//! a stranded `.tmp`, breaking the invariant. Don't reintroduce that.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Per-process counter mixed into the temp file name so concurrent
/// writers (threads in this process, or another process) never pick
/// the same `<path>.<pid>-<n>.tmp` sibling and race each other's
/// rename. See #416.
static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Build a temp sibling path for `path`, unique per call: `<pid>-<counter>`
/// is appended before `.tmp` so concurrent writers to the same target
/// never collide on the same temp name, while the rename below stays a
/// same-directory (same-filesystem) atomic-replace.
pub(crate) fn tmp_path_for(path: &Path) -> io::Result<PathBuf> {
    let mut tmp = path.to_path_buf();
    let name = tmp
        .file_name()
        .ok_or_else(|| io::Error::other("destination path has no file name"))?;
    let pid = std::process::id();
    let n = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut s = name.to_os_string();
    s.push(format!(".{pid}-{n}.tmp"));
    tmp.set_file_name(s);
    Ok(tmp)
}

/// How many temp names a save tries before giving up (#2188).
const MAX_TMP_ATTEMPTS: usize = 16;

/// Create the temp file with `create_new`, which refuses any existing path,
/// a planted symlink included (#2188). On `AlreadyExists` the next name from
/// `next_name` is tried; after [`MAX_TMP_ATTEMPTS`] the save fails. An
/// existing path is never opened.
fn create_temp_with(
    document: &Path,
    first: PathBuf,
    mut next_name: impl FnMut() -> io::Result<PathBuf>,
) -> io::Result<(File, PathBuf)> {
    let mut tmp = first;
    for attempt in 1..=MAX_TMP_ATTEMPTS {
        match OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(file) => return Ok((file, tmp)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                if attempt < MAX_TMP_ATTEMPTS {
                    tmp = next_name()?;
                }
            }
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        format!(
            "no free temporary file name for {} after {MAX_TMP_ATTEMPTS} tries; nothing written",
            document.display()
        ),
    ))
}

/// Give the open temp `file` the permissions of the regular file already at
/// `path`, if any. Applied to the handle (fchmod), never by path, so a swapped
/// temp name cannot be chmodded; the later rename-by-path window is inherent.
fn copy_existing_permissions(path: &Path, file: &File) -> io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => file.set_permissions(meta.permissions()),
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// The write was refused because the file already at the destination is
/// read-only. Carried as the inner error of an [`io::Error`] of kind
/// [`io::ErrorKind::PermissionDenied`]; detect it with [`is_read_only_file_refusal`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadOnlyTarget {
    /// The file name (no directory) that was left untouched.
    pub file_name: String,
}

impl std::fmt::Display for ReadOnlyTarget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} is read-only, so it was not replaced (clear the read-only flag to save)",
            self.file_name
        )
    }
}

impl std::error::Error for ReadOnlyTarget {}

/// Whether `error` is the [`ReadOnlyTarget`] refusal of [`atomic_write`].
pub fn is_read_only_file_refusal(error: &io::Error) -> bool {
    error
        .get_ref()
        .is_some_and(|inner| inner.is::<ReadOnlyTarget>())
}

/// Refuse when a regular file already at `path` is read-only.
fn refuse_read_only_target(path: &Path) -> io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() && meta.permissions().readonly() => Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            ReadOnlyTarget {
                file_name: path.file_name().map_or_else(
                    || path.display().to_string(),
                    |n| n.to_string_lossy().into(),
                ),
            },
        )),
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// The folder a document save targets does not exist (moved or deleted
/// outside the app). Carried as the inner error of an [`io::Error`] of kind
/// [`io::ErrorKind::NotFound`]; detect it with [`is_missing_parent_refusal`].
/// The library adapter also formats it into a `LibraryError::Backend` message
/// that names the library folder first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingParentDir {
    /// The folder that is gone.
    pub dir: PathBuf,
}

impl std::fmt::Display for MissingParentDir {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Short on purpose: the Messages panel keeps ~157 bytes. An io caller
        // appends the file path (which holds the folder); the library adapter
        // puts the folder in front itself.
        write!(f, "folder is gone (moved?), nothing written")
    }
}

impl std::error::Error for MissingParentDir {}

/// Whether `error` is the [`MissingParentDir`] refusal of [`atomic_write_existing_dir`].
pub fn is_missing_parent_refusal(error: &io::Error) -> bool {
    error
        .get_ref()
        .is_some_and(|inner| inner.is::<MissingParentDir>())
}

/// The regular file a document save through the symlink at `path` replaces,
/// or `path` itself when it is not a link (#1827).
fn resolve_document_target(path: &Path) -> io::Result<PathBuf> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => {
            let refused = |why: String| io::Error::new(io::ErrorKind::InvalidInput, why);
            let target = std::fs::canonicalize(path).map_err(|e| {
                refused(format!(
                    "{} is a symlink whose target cannot be resolved: {e}",
                    path.display()
                ))
            })?;
            if std::fs::metadata(&target).is_ok_and(|m| m.is_file()) {
                Ok(target)
            } else {
                Err(refused(format!(
                    "{} is a symlink to something that is not a regular file",
                    path.display()
                )))
            }
        }
        _ => Ok(path.to_path_buf()),
    }
}

/// Atomically write `bytes` to `path`. Creates parent directories
/// (if any) as a side effect — matches `std::fs::write` ergonomics. For a
/// document save into an existing folder use [`atomic_write_existing_dir`].
///
/// Fails with a [`ReadOnlyTarget`] error, leaving the file untouched, when
/// `path` is an existing read-only file. A symlink at `path` is replaced, not
/// followed.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_resolved(path, bytes, true, Landing::Replace)
}

/// [`atomic_write`] for a document that lives in a folder the project already
/// has: a missing parent folder is refused with [`MissingParentDir`] instead
/// of being re-created, so a save after the folder moved cannot scatter the
/// document into a half-project at the old location (#1828). A symlink to a
/// regular file is written through and survives (#1827).
pub fn atomic_write_existing_dir(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let target = resolve_document_target(path)?;
    write_resolved(&target, bytes, false, Landing::Replace)
}

/// [`atomic_write`] for a file that must not replace anything: when `path`
/// exists (a file, a link, a folder) the write fails with
/// [`io::ErrorKind::AlreadyExists`] and nothing at `path` changes, even when
/// it appeared while the bytes were written (#3249). The temp file is hard
/// linked to `path`; where the file system has no hard links (FAT, some
/// network mounts), `path` is created exclusively and the bytes written into
/// it, so nothing is replaced there either; a crash mid-write can then leave
/// a short file at `path`.
pub fn atomic_write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_resolved(path, bytes, true, Landing::NoReplace)
}

/// How the written temp file takes `path`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Landing {
    /// Rename over whatever is there.
    Replace,
    /// Never replace: see [`atomic_write_new`].
    NoReplace,
}

/// Give the temp file `tmp` (holding `bytes`) the name `path` only when
/// nothing is there.
fn link_no_replace(tmp: &Path, path: &Path, bytes: &[u8]) -> io::Result<()> {
    match std::fs::hard_link(tmp, path) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(e),
        // No hard links here: a rename would replace a file that appeared
        // after a check, so the name is created exclusively instead.
        Err(_) => create_new_with(path, bytes)?,
    }
    if let Err(e) = std::fs::remove_file(tmp) {
        // The file landed; only the temp name stays behind.
        tracing::warn!(
            path = %tmp.display(),
            error = %e,
            "could not remove the temp file of a write that landed"
        );
    }
    Ok(())
}

/// Create `path` exclusively (anything there, a dangling link included,
/// fails with AlreadyExists) and write `bytes` into it durably. A failed
/// write removes the file it created.
fn create_new_with(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    if let Err(e) = file.write_all(bytes).and_then(|()| file.sync_all()) {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(e);
    }
    Ok(())
}

fn write_resolved(
    path: &Path,
    bytes: &[u8],
    create_parents: bool,
    landing: Landing,
) -> io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        if create_parents {
            std::fs::create_dir_all(parent)?;
        } else if !parent.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                MissingParentDir {
                    dir: parent.to_path_buf(),
                },
            ));
        }
    }
    if landing == Landing::Replace {
        refuse_read_only_target(path)?;
    }
    let first = tmp_path_for(path)?;

    // Write the temp file and fsync it before the rename, so its bytes
    // are durable at the point the rename makes them visible at `path`.
    //
    // Clean up the temp sibling on any post-creation failure. The name is
    // now unique per writer (#416), so — unlike the old fixed `<path>.tmp`,
    // which the next write to the same target simply overwrote — a stranded
    // temp would never be reclaimed and repeated failures (a full or flaky
    // disk) would accumulate `<path>.<pid>-<n>.tmp` siblings unboundedly.
    let (mut file, tmp) = create_temp_with(path, first, || tmp_path_for(path))?;
    if let Err(e) = file.write_all(bytes).and_then(|()| file.sync_all()) {
        drop(file);
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    // A replaced file keeps its permissions (a 0600 file stays 0600).
    let permissions = copy_existing_permissions(path, &file);
    drop(file);
    if let Err(e) = permissions {
        tracing::warn!(
            path = %path.display(),
            error = %e,
            "could not keep the replaced file's permissions; writing with default ones"
        );
    }
    let landed = match landing {
        Landing::Replace => std::fs::rename(&tmp, path),
        Landing::NoReplace => link_no_replace(&tmp, path, bytes),
    };
    if let Err(e) = landed {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }

    // Fsync the destination directory so the rename entry itself is
    // durable (Unix only — Windows `MoveFileExW` is durable without
    // this, and opening a directory handle there fails). Best-effort:
    // the data is already safe on disk, so a directory-fsync failure
    // shouldn't fail a write that otherwise succeeded.
    #[cfg(unix)]
    {
        let dir = match path.parent() {
            Some(p) if !p.as_os_str().is_empty() => p,
            _ => Path::new("."),
        };
        if let Ok(dir_file) = File::open(dir) {
            let _ = dir_file.sync_all();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// True if `dir` contains a leftover atomic-write temp sibling
    /// (`*.tmp`). `atomic_write` picks a unique per-writer name (#416),
    /// so tests must scan for any match instead of a fixed name.
    fn has_stray_tmp(dir: &Path) -> bool {
        std::fs::read_dir(dir)
            .unwrap()
            .filter_map(Result::ok)
            .any(|entry| entry.path().extension().is_some_and(|ext| ext == "tmp"))
    }

    #[test]
    fn round_trip_creates_destination() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("hello.txt");
        atomic_write(&path, b"hi").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"hi");
        assert!(!has_stray_tmp(dir.path()));
    }

    /// #3249: a new file is written whole, and a file already there (or a
    /// folder) is never replaced.
    #[test]
    fn a_new_file_write_never_replaces_what_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a/new.bin");
        atomic_write_new(&path, b"first").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"first");

        let error = atomic_write_new(&path, b"second").unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists, "{error}");
        assert_eq!(std::fs::read(&path).unwrap(), b"first");
        let folder = dir.path().join("a/taken");
        std::fs::create_dir(&folder).unwrap();
        let error = atomic_write_new(&folder, b"x").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists, "{error}");
        assert!(!has_stray_tmp(&dir.path().join("a")));
    }

    /// #3249: the landing step itself refuses a name that appeared after the
    /// temp file was written, on the hard-link path and on the create-new
    /// fallback, and leaves what appeared untouched.
    #[test]
    fn a_file_that_appears_before_the_landing_is_never_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let tmp = dir.path().join("copy.bin.tmp");
        std::fs::write(&tmp, b"ours").unwrap();
        let path = dir.path().join("copy.bin");
        // Someone else's file lands between the write and the link.
        std::fs::write(&path, b"theirs").unwrap();

        let error = link_no_replace(&tmp, &path, b"ours").unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists, "{error}");
        assert_eq!(std::fs::read(&path).unwrap(), b"theirs");
        // The fallback, as on a file system with no hard links.
        let error = create_new_with(&path, b"ours").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists, "{error}");
        assert_eq!(std::fs::read(&path).unwrap(), b"theirs");
    }

    /// #3249: a dangling link at the name counts as taken on both landings,
    /// so the write never follows it to create a file elsewhere.
    #[cfg(unix)]
    #[test]
    fn a_dangling_link_at_the_name_is_never_followed() {
        let dir = tempfile::tempdir().unwrap();
        let elsewhere = dir.path().join("elsewhere.bin");
        let path = dir.path().join("copy.bin");
        std::os::unix::fs::symlink(&elsewhere, &path).unwrap();
        let tmp = dir.path().join("copy.bin.tmp");
        std::fs::write(&tmp, b"ours").unwrap();

        let linked = link_no_replace(&tmp, &path, b"ours").unwrap_err();
        let created = create_new_with(&path, b"ours").unwrap_err();

        assert_eq!(linked.kind(), io::ErrorKind::AlreadyExists, "{linked}");
        assert_eq!(created.kind(), io::ErrorKind::AlreadyExists, "{created}");
        assert!(!elsewhere.exists());
        assert!(
            std::fs::symlink_metadata(&path)
                .unwrap()
                .file_type()
                .is_symlink()
        );
    }

    /// #3249 review: where hard links fail (FAT), the name is created
    /// exclusively, so a file that appeared after any check is still not
    /// replaced; a rename there would replace it.
    #[test]
    fn the_no_hard_link_landing_creates_the_name_and_never_replaces() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("new.bin");
        create_new_with(&path, b"first").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"first");

        let error = create_new_with(&path, b"second").unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists, "{error}");
        assert_eq!(std::fs::read(&path).unwrap(), b"first");
        #[cfg(unix)]
        {
            let link = dir.path().join("dangling.bin");
            std::os::unix::fs::symlink(dir.path().join("nowhere"), &link).unwrap();
            let error = create_new_with(&link, b"x").unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::AlreadyExists, "{error}");
            assert!(!dir.path().join("nowhere").exists(), "not followed");
        }
    }

    #[cfg(unix)]
    #[test]
    fn overwrite_keeps_the_original_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("secret.txt");
        std::fs::write(&path, b"old").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        atomic_write(&path, b"new").unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    #[test]
    fn a_missing_destination_is_not_a_permission_copy_failure() {
        let dir = tempfile::tempdir().unwrap();
        let file = File::create(dir.path().join("t.tmp")).unwrap();
        copy_existing_permissions(&dir.path().join("absent"), &file).unwrap();
    }

    #[test]
    fn an_unreadable_destination_does_not_fail_the_write() {
        // A directory is not a regular file: its permissions are never
        // copied, and the write still reports its own outcome only.
        let dir = tempfile::tempdir().unwrap();
        let file = File::create(dir.path().join("t.tmp")).unwrap();
        copy_existing_permissions(dir.path(), &file).unwrap();
    }

    #[test]
    fn a_read_only_destination_is_refused_and_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("locked.txt");
        std::fs::write(&path, b"old").unwrap();
        let mut perms = std::fs::metadata(&path).unwrap().permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&path, perms).unwrap();

        let error = atomic_write(&path, b"new").unwrap_err();

        assert!(is_read_only_file_refusal(&error), "got {error}");
        assert!(error.to_string().contains("locked.txt"));
        assert_eq!(std::fs::read(&path).unwrap(), b"old");
        assert!(!has_stray_tmp(dir.path()));

        let mut perms = std::fs::metadata(&path).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        std::fs::set_permissions(&path, perms).unwrap();
        atomic_write(&path, b"new").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
    }

    #[test]
    fn overwrites_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        std::fs::write(&path, b"old").unwrap();
        atomic_write(&path, b"new").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
    }

    #[test]
    fn creates_parent_directory() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a/b/c.txt");
        atomic_write(&path, b"deep").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"deep");
    }

    #[test]
    fn writes_empty_and_large_payloads_and_leaves_no_tmp() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("d.bin");

        atomic_write(&path, b"").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"");
        assert!(!has_stray_tmp(dir.path()));

        // Overwrite with a multi-page payload to exercise write_all +
        // sync_all across more than one filesystem block.
        let big = vec![0xABu8; 256 * 1024];
        atomic_write(&path, &big).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), big);
        assert!(!has_stray_tmp(dir.path()));
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_planted_at_the_temp_name_is_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("victim.txt");
        std::fs::write(&outside, b"victim").unwrap();
        let path = dir.path().join("doc.snxsch");
        std::fs::write(&path, b"old").unwrap();
        // Plant links over the next temp names this process will pick.
        let start = TMP_COUNTER.load(Ordering::Relaxed);
        let pid = std::process::id();
        for n in start..start + 8 {
            let link = dir.path().join(format!("doc.snxsch.{pid}-{n}.tmp"));
            std::os::unix::fs::symlink(&outside, &link).unwrap();
        }

        atomic_write(&path, b"new").unwrap();

        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        assert_eq!(std::fs::read(&outside).unwrap(), b"victim");
        assert!(
            !std::fs::symlink_metadata(&path)
                .unwrap()
                .file_type()
                .is_symlink(),
            "a planted link must not be renamed over the document"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_link_at_the_first_name_yields_the_second_name() {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("victim.txt");
        std::fs::write(&outside, b"victim").unwrap();
        let doc = dir.path().join("doc.snxsch");
        let first = dir.path().join("doc.snxsch.1-0.tmp");
        let second = dir.path().join("doc.snxsch.1-1.tmp");
        std::os::unix::fs::symlink(&outside, &first).unwrap();
        let next = second.clone();

        let (_file, got) = create_temp_with(&doc, first.clone(), || Ok(next.clone())).unwrap();

        assert_eq!(got, second);
        assert_eq!(std::fs::read(&outside).unwrap(), b"victim");
        assert!(
            std::fs::symlink_metadata(&first)
                .unwrap()
                .file_type()
                .is_symlink()
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_temp_has_the_documents_mode_before_the_rename() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let doc = dir.path().join("secret.txt");
        std::fs::write(&doc, b"old").unwrap();
        std::fs::set_permissions(&doc, std::fs::Permissions::from_mode(0o640)).unwrap();
        let (file, tmp) =
            create_temp_with(&doc, dir.path().join("t.tmp"), || unreachable!()).unwrap();

        copy_existing_permissions(&doc, &file).unwrap();

        let mode = std::fs::metadata(&tmp).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o640);
    }

    #[cfg(unix)]
    #[test]
    fn exhausting_the_temp_names_fails_and_leaves_the_document() {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("victim.txt");
        std::fs::write(&outside, b"victim").unwrap();
        let path = dir.path().join("doc.snxsch");
        std::fs::write(&path, b"old").unwrap();
        let link = dir.path().join("doc.snxsch.stuck.tmp");
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        let mut calls = 0;

        let err = create_temp_with(&path, link.clone(), || {
            calls += 1;
            Ok(link.clone())
        })
        .unwrap_err();

        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        assert!(err.to_string().contains("doc.snxsch"));
        assert!(!err.to_string().contains("stuck"));
        assert_eq!(calls, MAX_TMP_ATTEMPTS - 1);
        assert_eq!(std::fs::read(&outside).unwrap(), b"victim");
        assert_eq!(std::fs::read(&path).unwrap(), b"old");
    }

    #[test]
    fn tmp_path_for_is_unique_per_call() {
        let path = Path::new("/some/dir/table.json");
        let a = tmp_path_for(path).unwrap();
        let b = tmp_path_for(path).unwrap();
        assert_ne!(a, b, "two writers must not pick the same tmp sibling");
        // Both still live next to the target so the rename stays atomic
        // on the same filesystem.
        assert_eq!(a.parent(), path.parent());
        assert_eq!(b.parent(), path.parent());
    }

    #[test]
    fn a_post_creation_failure_leaves_no_stray_tmp() {
        // Force the rename to fail *after* the temp file is created: the
        // target is a non-empty directory, which no platform lets a file
        // rename replace. The unique-per-writer temp (#416) must still be
        // cleaned up here — otherwise repeated failures would accumulate
        // `<path>.<pid>-<n>.tmp` siblings, since (unlike the old fixed name)
        // nothing ever overwrites them.
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("occupant"), b"x").unwrap();

        let result = atomic_write(&target, b"data");

        assert!(
            result.is_err(),
            "rename onto a non-empty directory must fail"
        );
        assert!(
            !has_stray_tmp(dir.path()),
            "the temp sibling must be cleaned up after a failed rename",
        );
    }

    #[test]
    fn existing_dir_write_refuses_a_missing_parent_and_creates_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("moved");
        let err = atomic_write_existing_dir(&gone.join("a.txt"), b"x").unwrap_err();
        assert!(is_missing_parent_refusal(&err), "{err}");
        assert!(!gone.exists(), "the folder must not be re-created");
    }

    #[test]
    fn existing_dir_write_writes_into_an_existing_folder() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        atomic_write_existing_dir(&path, b"x").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"x");
    }

    #[test]
    fn plain_write_still_creates_missing_parents() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("new/sub/a.txt");
        atomic_write(&path, b"x").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"x");
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_is_written_through_and_survives() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real.txt");
        let link = dir.path().join("link.txt");
        std::fs::write(&real, b"old").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        atomic_write_existing_dir(&link, b"new").unwrap();
        assert!(
            std::fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(std::fs::read(&real).unwrap(), b"new");
        assert!(!has_stray_tmp(dir.path()));
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_into_another_folder_keeps_the_temp_beside_the_target() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let real = b.join("real.txt");
        std::fs::write(&real, b"old").unwrap();
        std::os::unix::fs::symlink(&real, a.join("link.txt")).unwrap();
        atomic_write_existing_dir(&a.join("link.txt"), b"new").unwrap();
        assert_eq!(std::fs::read(&real).unwrap(), b"new");
        assert!(!has_stray_tmp(&a) && !has_stray_tmp(&b));
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_to_a_read_only_target_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real.txt");
        let link = dir.path().join("link.txt");
        std::fs::write(&real, b"old").unwrap();
        let mut perms = std::fs::metadata(&real).unwrap().permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&real, perms).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let err = atomic_write_existing_dir(&link, b"new").unwrap_err();
        assert!(is_read_only_file_refusal(&err), "{err}");
        assert_eq!(std::fs::read(&real).unwrap(), b"old");
    }

    #[cfg(unix)]
    #[test]
    fn a_dangling_symlink_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("link.txt");
        std::os::unix::fs::symlink(dir.path().join("absent.txt"), &link).unwrap();
        assert!(atomic_write_existing_dir(&link, b"new").is_err());
        assert!(
            std::fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
    }

    #[cfg(unix)]
    #[test]
    fn plain_write_replaces_a_symlink_and_never_writes_through_it() {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("outside.txt");
        let link = dir.path().join("cache.txt");
        std::fs::write(&outside, b"precious").unwrap();
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        atomic_write(&link, b"new").unwrap();
        assert_eq!(std::fs::read(&outside).unwrap(), b"precious");
        let meta = std::fs::symlink_metadata(&link).unwrap();
        assert!(!meta.file_type().is_symlink());
        assert_eq!(std::fs::read(&link).unwrap(), b"new");
    }

    #[cfg(unix)]
    #[test]
    fn a_document_save_through_a_link_to_a_directory_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("link.txt");
        std::os::unix::fs::symlink(dir.path(), &link).unwrap();
        assert!(atomic_write_existing_dir(&link, b"new").is_err());
    }

    #[test]
    fn existing_dir_write_treats_a_file_parent_as_a_missing_folder() {
        let dir = tempfile::tempdir().unwrap();
        let blocker = dir.path().join("blocker");
        std::fs::write(&blocker, b"x").unwrap();
        let err = atomic_write_existing_dir(&blocker.join("a.txt"), b"x").unwrap_err();
        assert!(is_missing_parent_refusal(&err), "{err}");
    }
}
