//! The Python runtime as installed: a folder in the person's own data
//! folder, never in the app's, with a manifest naming every file and its
//! SHA-256 (DECISIONS 2026-11-27, Q61). It comes as one zip download,
//! pinned by hash in this build and signed with Ed25519; it is unpacked
//! beside the old runtime, checked file by file, made read-only and only
//! then swapped in, so a failed install leaves the old one in place.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read as _;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use signex_notebook::cell::{RuntimeStatus, sha256_hex};

use crate::protocol::WORKER_PROTOCOL;

/// The runtime's folder inside the person's data folder.
pub const RUNTIME_FOLDER: &str = "python-runtime";
/// The manifest at the top of the runtime folder.
pub const RUNTIME_MANIFEST: &str = "signex-runtime.json";
/// The manifest's format token.
const MANIFEST_FORMAT: &str = "signex-python-runtime/1";

/// What the runtime folder holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeManifest {
    pub format: String,
    /// The CPython version, `3.12.7`.
    pub python: String,
    /// The platform it was built for, as [`this_platform`] names it.
    pub platform: String,
    /// The worker binary, a `/`-separated path inside the folder.
    pub worker: String,
    /// The [`WORKER_PROTOCOL`] its worker speaks.
    pub protocol: u32,
    /// Every file but the manifest, by its `/`-separated path, with its
    /// SHA-256 in lower-case hex.
    pub files: BTreeMap<String, String>,
}

/// A runtime folder that opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledRuntime {
    pub root: PathBuf,
    pub manifest: RuntimeManifest,
}

impl InstalledRuntime {
    /// The name a cached result keeps of the runtime: `Python 3.12.7`.
    pub fn version(&self) -> String {
        format!("Python {}", self.manifest.python)
    }

    pub fn status(&self) -> RuntimeStatus {
        RuntimeStatus::Ready {
            version: self.version(),
        }
    }

    /// The worker binary.
    pub fn worker(&self) -> PathBuf {
        inside(&self.root, &self.manifest.worker).unwrap_or_else(|| self.root.join("missing"))
    }
}

/// Why no runtime opened.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RuntimeProblem {
    #[error("no Python runtime is installed")]
    NotInstalled,
    #[error("the Python runtime's manifest could not be read: {reason}")]
    Unreadable { reason: String },
    #[error("the Python runtime was made for another Signex ({found})")]
    OtherFormat { found: String },
    #[error("the Python runtime is for {found}, not this computer")]
    OtherPlatform { found: String },
    #[error("the Python runtime changed since it was installed: {file}")]
    Changed { file: String },
    /// [`crate::cells_run_here`] is false: the OS cannot confine a worker
    /// here yet (#3215).
    #[error("OS confinement for cells is not available on this platform yet")]
    NoConfinement,
}

/// Why an install did not finish. The old runtime, if any, is untouched.
#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    #[error("no Python runtime is published for this build of Signex")]
    NotPublished,
    #[error("the download is not the runtime this build expects (checksum differs)")]
    HashMismatch,
    #[error("the download's signature does not match")]
    BadSignature,
    #[error("the download holds an entry that would land outside its folder: {name}")]
    UnsafeEntry { name: String },
    #[error("the download could not be unpacked: {0}")]
    Archive(String),
    #[error("the downloaded runtime did not check out: {0}")]
    Problem(#[from] RuntimeProblem),
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

/// One runtime build as this Signex expects it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuntimePin<'a> {
    pub python: &'a str,
    pub platform: &'a str,
    pub url: &'a str,
    /// The detached Ed25519 signature of the zip.
    pub signature_url: &'a str,
    /// SHA-256 of the zip, lower-case hex.
    pub sha256: &'a str,
    /// The Ed25519 public key the signature is checked with.
    pub public_key: &'a [u8],
    /// The download's size, for the menu row ("130 MB").
    pub bytes: u64,
}

/// The runtimes this build installs, one per platform. Filled by the
/// release that publishes the runtime; until then Install Python runtime…
/// says none is published.
const PUBLISHED: &[RuntimePin<'static>] = &[];

/// The platform name a manifest and a pin carry: `x86_64-linux`.
pub fn this_platform() -> String {
    format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS)
}

/// This platform's published runtime, if there is one.
pub fn published_pin() -> Option<&'static RuntimePin<'static>> {
    let platform = this_platform();
    PUBLISHED.iter().find(|pin| pin.platform == platform)
}

/// Open the runtime in `data_dir`: its manifest read and checked, and the
/// worker binary's checksum checked. [`verify_files`] checks the rest.
pub fn open_runtime(data_dir: &Path) -> Result<InstalledRuntime, RuntimeProblem> {
    open_at(&data_dir.join(RUNTIME_FOLDER))
}

fn open_at(root: &Path) -> Result<InstalledRuntime, RuntimeProblem> {
    let bytes = match std::fs::read(root.join(RUNTIME_MANIFEST)) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(RuntimeProblem::NotInstalled);
        }
        Err(error) => {
            return Err(RuntimeProblem::Unreadable {
                reason: error.to_string(),
            });
        }
    };
    let manifest: RuntimeManifest =
        serde_json::from_slice(&bytes).map_err(|error| RuntimeProblem::Unreadable {
            reason: error.to_string(),
        })?;
    if manifest.format != MANIFEST_FORMAT || manifest.protocol != WORKER_PROTOCOL {
        return Err(RuntimeProblem::OtherFormat {
            found: format!("{} protocol {}", manifest.format, manifest.protocol),
        });
    }
    if manifest.platform != this_platform() {
        return Err(RuntimeProblem::OtherPlatform {
            found: manifest.platform,
        });
    }
    let runtime = InstalledRuntime {
        root: root.to_path_buf(),
        manifest,
    };
    // Each time it opens, every file against its manifest and nothing
    // else: a changed `libpython` or standard-library file, or a planted
    // `.pth`, `sitecustomize.py` or extension module, would run in every
    // later worker before the hook is in (security review 2, minor 12).
    // The worker is one of the files, so `verify_files` checks it; it must
    // be named, or it would be run unchecked.
    if !runtime
        .manifest
        .files
        .contains_key(&runtime.manifest.worker)
    {
        return Err(RuntimeProblem::Changed {
            file: runtime.manifest.worker.clone(),
        });
    }
    verify_files(&runtime)?;
    Ok(runtime)
}

/// Check every file of `runtime` against its manifest, and that it holds
/// no file the manifest does not name (a planted extension module).
pub fn verify_files(runtime: &InstalledRuntime) -> Result<(), RuntimeProblem> {
    for path in runtime.manifest.files.keys() {
        check_file(runtime, path)?;
    }
    only_named_files(runtime)
}

/// That `runtime` holds no file or link the manifest does not name.
fn only_named_files(runtime: &InstalledRuntime) -> Result<(), RuntimeProblem> {
    let mut found = BTreeSet::new();
    list_files(&runtime.root, &runtime.root, &mut found).map_err(|error| {
        RuntimeProblem::Unreadable {
            reason: error.to_string(),
        }
    })?;
    found.remove(RUNTIME_MANIFEST);
    match found
        .iter()
        .find(|file| !runtime.manifest.files.contains_key(*file))
    {
        Some(extra) => Err(RuntimeProblem::Changed {
            file: extra.clone(),
        }),
        None => Ok(()),
    }
}

fn check_file(runtime: &InstalledRuntime, path: &str) -> Result<(), RuntimeProblem> {
    let changed = || RuntimeProblem::Changed {
        file: path.to_string(),
    };
    let expected = runtime.manifest.files.get(path).ok_or_else(changed)?;
    let file = inside(&runtime.root, path).ok_or_else(changed)?;
    let bytes = std::fs::read(file).map_err(|_| changed())?;
    if sha256_hex(&bytes).eq_ignore_ascii_case(expected) {
        Ok(())
    } else {
        Err(changed())
    }
}

/// Every regular file under `dir`, as `/`-separated paths from `root`.
/// A link is listed too, so a planted link is a changed runtime.
fn list_files(root: &Path, dir: &Path, found: &mut BTreeSet<String>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let path = entry.path();
        if kind.is_dir() {
            list_files(root, &path, found)?;
            continue;
        }
        let relative = path.strip_prefix(root).unwrap_or(&path);
        let parts: Vec<String> = relative
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect();
        found.insert(parts.join("/"));
    }
    Ok(())
}

/// `relative`, a `/`-separated path, under `root`; `None` when it would
/// leave it (`..`, an absolute path, a drive).
fn inside(root: &Path, relative: &str) -> Option<PathBuf> {
    let path = Path::new(relative);
    path.components()
        .all(|part| matches!(part, Component::Normal(_)))
        .then(|| root.join(path))
}

/// Install the runtime zip `archive` with its detached `signature` into
/// `data_dir`, once its checksum is `pin`'s and its signature checks with
/// `pin`'s key. Blocking: the app calls it from a task.
pub fn install_from_archive(
    archive: &[u8],
    signature: &[u8],
    pin: &RuntimePin<'_>,
    data_dir: &Path,
) -> Result<InstalledRuntime, InstallError> {
    if !sha256_hex(archive).eq_ignore_ascii_case(pin.sha256) {
        return Err(InstallError::HashMismatch);
    }
    let key = ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, pin.public_key);
    key.verify(archive, signature)
        .map_err(|_| InstallError::BadSignature)?;
    std::fs::create_dir_all(data_dir)?;
    let root = data_dir.join(RUNTIME_FOLDER);
    let staging = data_dir.join(format!("{RUNTIME_FOLDER}.partial"));
    let old = data_dir.join(format!("{RUNTIME_FOLDER}.old"));
    let leftovers: &dyn Leftovers = &Disk;
    leftovers.remove(&staging)?;
    // A `.old` left by an earlier install is only in the way if it stays;
    // the swap below says so then.
    let _removed = leftovers.remove(&old);
    std::fs::create_dir_all(&staging)?;
    // `open_at` has checked every file against the manifest.
    let unpacked = unpack(archive, &staging).and_then(|()| {
        let runtime = open_at(&staging)?;
        if runtime.manifest.python != pin.python {
            return Err(InstallError::Problem(RuntimeProblem::OtherFormat {
                found: runtime.version(),
            }));
        }
        make_read_only(&staging)?;
        Ok(runtime)
    });
    let runtime = match unpacked {
        Ok(runtime) => runtime,
        Err(error) => {
            leftovers.remove(&staging)?;
            return Err(error);
        }
    };
    if root.exists() {
        std::fs::rename(&root, &old)?;
    }
    if let Err(error) = std::fs::rename(&staging, &root) {
        // Put the old runtime back; the new one stays as `.partial`.
        if old.exists() {
            std::fs::rename(&old, &root)?;
        }
        return Err(error.into());
    }
    // The new runtime is in place: the old folder not going away is not a
    // failed install, and the next one clears it.
    let _removed = leftovers.remove(&old);
    Ok(InstalledRuntime {
        root,
        manifest: runtime.manifest,
    })
}

/// The folders an install clears, reached through this trait so the
/// removal's file access has one place.
trait Leftovers {
    /// Remove `leftover` and what is in it; nothing when it is not there.
    fn remove(&self, leftover: &Path) -> Result<(), InstallError>;
}

/// The real file system.
struct Disk;

impl Leftovers for Disk {
    fn remove(&self, leftover: &Path) -> Result<(), InstallError> {
        remove_tree(leftover)?;
        Ok(())
    }
}

/// Unpack `archive` into `dest`: regular files and folders only, each
/// inside `dest`.
fn unpack(archive: &[u8], dest: &Path) -> Result<(), InstallError> {
    const LINK: u32 = 0o120_000;
    const KIND: u32 = 0o170_000;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(archive))
        .map_err(|error| InstallError::Archive(error.to_string()))?;
    for index in 0..zip.len() {
        let mut entry = zip
            .by_index(index)
            .map_err(|error| InstallError::Archive(error.to_string()))?;
        // An entry whose name is not readable text is unsafe by itself.
        let name = entry
            .name()
            .map_err(|_| InstallError::UnsafeEntry {
                name: format!("entry {index}"),
            })?
            .to_string();
        let unsafe_entry = || InstallError::UnsafeEntry { name: name.clone() };
        let relative = entry.enclosed_name().ok_or_else(unsafe_entry)?;
        if entry.unix_mode().is_some_and(|mode| mode & KIND == LINK) {
            return Err(unsafe_entry());
        }
        let path = dest.join(relative);
        if entry.is_dir() {
            std::fs::create_dir_all(&path)?;
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut bytes = Vec::new();
        entry
            .read_to_end(&mut bytes)
            .map_err(|error| InstallError::Archive(error.to_string()))?;
        std::fs::write(&path, bytes)?;
        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = (mode & 0o555) | 0o444;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode))?;
        }
    }
    Ok(())
}

/// Every file under `dir` read-only, so a cell or a stray tool cannot
/// change the runtime in place.
fn make_read_only(dir: &Path) -> std::io::Result<()> {
    set_read_only(dir, true)
}

/// Every file and folder under `dir`, and `dir` itself, read-only or
/// writable again. A folder is unlocked before what is in it is reached
/// and locked after, so its entries can be changed on the way. Windows
/// keeps no read-only flag on a folder, so only its files are locked
/// there.
fn set_read_only(dir: &Path, read_only: bool) -> std::io::Result<()> {
    if !read_only {
        set_folder_flag(dir, false)?;
    }
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            set_read_only(&path, read_only)?;
        } else if entry.file_type()?.is_file() {
            let mut permissions = std::fs::metadata(&path)?.permissions();
            set_flag(&mut permissions, read_only);
            std::fs::set_permissions(&path, permissions)?;
        }
    }
    if read_only {
        set_folder_flag(dir, true)?;
    }
    Ok(())
}

#[cfg(unix)]
fn set_folder_flag(dir: &Path, read_only: bool) -> std::io::Result<()> {
    let mut permissions = std::fs::metadata(dir)?.permissions();
    set_flag(&mut permissions, read_only);
    std::fs::set_permissions(dir, permissions)
}

#[cfg(not(unix))]
fn set_folder_flag(_dir: &Path, _read_only: bool) -> std::io::Result<()> {
    Ok(())
}

#[cfg(unix)]
fn set_flag(permissions: &mut std::fs::Permissions, read_only: bool) {
    use std::os::unix::fs::PermissionsExt as _;
    let mode = permissions.mode();
    permissions.set_mode(if read_only {
        mode & !0o222
    } else {
        mode | 0o200
    });
}

#[cfg(not(unix))]
fn set_flag(permissions: &mut std::fs::Permissions, read_only: bool) {
    permissions.set_readonly(read_only);
}

/// Remove `dir` and everything in it, read-only files too; nothing when it
/// is not there.
fn remove_tree(dir: &Path) -> std::io::Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    set_read_only(dir, false)?;
    std::fs::remove_dir_all(dir)
}

#[cfg(test)]
#[path = "install_tests.rs"]
mod tests;
