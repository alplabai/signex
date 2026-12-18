//! `ScopedFs` (write-ledger.md, B7): every file the native ports touch is
//! reached through an effect's confine, on roots the configurator opened.
//! The configurator opens each confine root when it grants it
//! ([`ScopedFs::open`], [`ScopedFs::bind`]) and releases it when the grant
//! ends ([`ScopedFs::release`]); no read or write opens a root by its path
//! again, so a root swapped for a link or moved after the grant does not move
//! the confine. After a rename it authorized, the configurator moves a root
//! to its new path with [`ScopedFs::rebind`], which takes the new place only
//! when it is the same folder. A key must lie under one of the scope's roots
//! by whole names, that root must be one the configurator opened, and on
//! disk the read or write is decided on the opened handles below it
//! (`signex_io_platform_fs::Root`). Each refusal maps to its typed `Failure`.
//!
//! The roots are shared: a port holds the [`Scoped`] root it was given for
//! the length of one operation, while the configurator binds and releases
//! others through a shared reference.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fmt;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

use signex_io::{EffectScope, Failure, StoreKey};
use signex_io_platform_fs::{ConfineError, ConfineKind, Root};

/// The confine roots the configurator opened and holds, each under its key.
#[derive(Debug, Default)]
pub struct ScopedFs {
    roots: RwLock<Vec<(StoreKey, Arc<Root>)>>,
}

/// A root the configurator could not open or move: its key and why.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RootRefused {
    pub key: StoreKey,
    /// The port's failure.
    pub failure: Failure,
    /// The block's own kind when it refused the folder, kept typed where
    /// `failure` has no variant for it (`NoStableIdentity`, `NotAFile`, ..).
    pub cause: Option<ConfineKind>,
}

impl RootRefused {
    fn new(key: StoreKey, failure: Failure) -> Self {
        Self {
            key,
            failure,
            cause: None,
        }
    }
}

impl fmt::Display for RootRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "confine root {} cannot be opened: {:?}",
            self.key, self.failure
        )
    }
}

impl std::error::Error for RootRefused {}

/// The held root a key is confined to, and the key's path.
#[derive(Debug, Clone)]
pub struct Scoped {
    root: Arc<Root>,
    path: PathBuf,
}

impl Scoped {
    /// The held root the key lies under.
    #[must_use]
    pub fn root(&self) -> &Root {
        &self.root
    }

    /// The path the key names.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl ScopedFs {
    /// Open and bind each of `roots`, the confine roots the configurator
    /// grants.
    ///
    /// # Errors
    ///
    /// The first root that cannot be bound, as [`ScopedFs::bind`] says.
    pub fn open(roots: impl IntoIterator<Item = StoreKey>) -> Result<Self, RootRefused> {
        let scoped = Self::default();
        for key in roots {
            scoped.bind(key)?;
        }
        Ok(scoped)
    }

    /// Open and bind `key` as a confine root, in place of any root bound
    /// for it: the configurator's grant. A bound root is refused once it is
    /// gone from its path or something else is there.
    ///
    /// # Errors
    ///
    /// [`RootRefused`] names the key and why: a key with no local path, or
    /// a folder that cannot be resolved, opened or identified.
    pub fn bind(&self, key: StoreKey) -> Result<(), RootRefused> {
        let root = open_root(&key)?;
        let mut roots = self.write_roots();
        roots.retain(|(held, _)| *held != key);
        roots.push((key, Arc::new(root)));
        Ok(())
    }

    /// Release the root bound for `key`: later reads and writes under it
    /// are refused. A [`Scoped`] handed out before keeps its root until it
    /// is dropped. Whether a root was bound for `key`.
    pub fn release(&self, key: &StoreKey) -> bool {
        let mut roots = self.write_roots();
        let before = roots.len();
        roots.retain(|(held, _)| held != key);
        roots.len() != before
    }

    /// Move the root bound for `from` to `to` after a rename the
    /// configurator authorized: the folder at `to` is opened and taken only
    /// when it is the folder bound for `from` (same identity), and `from` is
    /// released.
    ///
    /// # Errors
    ///
    /// [`RootRefused`] for `to`: no root bound for `from`, or another folder
    /// at `to` (`RefusedReference`); a key with no local path, or a folder
    /// that cannot be opened, as [`ScopedFs::bind`] says. Nothing changes.
    pub fn rebind(&self, from: &StoreKey, to: StoreKey) -> Result<(), RootRefused> {
        let moved = open_root(&to)?;
        let mut roots = self.write_roots();
        let same = roots
            .iter()
            .any(|(held, root)| held == from && root.is_same_folder(&moved));
        if !same {
            return Err(RootRefused::new(to, Failure::RefusedReference));
        }
        roots.retain(|(held, _)| held != from && *held != to);
        roots.push((to, Arc::new(moved)));
        Ok(())
    }

    /// The held root of `scope`'s read confine that holds `key`.
    ///
    /// # Errors
    ///
    /// As [`ScopedFs::for_write`], for the read confine.
    pub fn for_read(&self, scope: &EffectScope, key: &StoreKey) -> Result<Scoped, Failure> {
        self.under(scope.confine().read(), key)
    }

    /// The held root of `scope`'s write confine that holds `key`.
    ///
    /// # Errors
    ///
    /// `RefusedReference` for a key under none of the confine's roots the
    /// configurator opened; `UnsupportedKey` for one this platform cannot
    /// name.
    pub fn for_write(&self, scope: &EffectScope, key: &StoreKey) -> Result<Scoped, Failure> {
        self.under(scope.confine().write(), key)
    }

    /// The held root, among `granted`, that holds `key`: the deepest of the
    /// granted roots the key lies under that the configurator opened.
    fn under(&self, granted: &BTreeSet<StoreKey>, key: &StoreKey) -> Result<Scoped, Failure> {
        let roots = self.read_roots();
        let root = granted
            .iter()
            .filter(|root| key.starts_with(root))
            .filter_map(|root| roots.iter().find(|(held, _)| held == root))
            .max_by_key(|(held, _)| held.names().len())
            .map(|(_, root)| Arc::clone(root))
            .ok_or(Failure::RefusedReference)?;
        let path = path_of(key).ok_or(Failure::UnsupportedKey)?;
        Ok(Scoped { root, path })
    }

    // A poisoned lock only means a panic elsewhere while it was held; the
    // list it guards is whole after every step, so it is used as it is.
    fn read_roots(&self) -> RwLockReadGuard<'_, Vec<(StoreKey, Arc<Root>)>> {
        self.roots.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write_roots(&self) -> RwLockWriteGuard<'_, Vec<(StoreKey, Arc<Root>)>> {
        self.roots.write().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Open the folder `key` names as a root.
fn open_root(key: &StoreKey) -> Result<Root, RootRefused> {
    let Some(path) = path_of(key) else {
        return Err(RootRefused::new(key.clone(), Failure::UnsupportedKey));
    };
    Root::open(&path).map_err(|error| RootRefused {
        key: key.clone(),
        cause: Some(error.kind()),
        failure: failure_of(error),
    })
}

/// The port's failure of a confined read or write. `signex_io::Failure` has
/// no variant yet for `NotAFile`, `TooLarge`, `AlreadyExists`,
/// `PermissionsNotKept`, `NoStableIdentity`, `NoReplaceUnsupported`, `Busy`
/// or `Unavailable`, so
/// they answer `Io` here; callers that need them keep the
/// [`ConfineError::kind`] (as [`RootRefused::cause`] does).
pub(crate) fn failure_of(error: ConfineError) -> Failure {
    match error {
        ConfineError::NotFound => Failure::NotFound,
        ConfineError::MissingParentDir => Failure::MissingParentDir,
        ConfineError::Outside | ConfineError::Link => Failure::RefusedReference,
        ConfineError::ReadOnly(cause) => Failure::ReadOnly(cause.to_string()),
        ConfineError::PermissionNeeded(cause) => Failure::PermissionNeeded(cause.to_string()),
        ConfineError::UnsupportedName => Failure::UnsupportedKey,
        other => Failure::Io(other.to_string()),
    }
}

/// The path `key` names: its root, then each name as one plain component. A
/// part the platform cannot hold, or a name the platform reads as more than
/// one plain component, gives `None`.
fn path_of(key: &StoreKey) -> Option<PathBuf> {
    let mut path = PathBuf::from(os_string(key.root_bytes())?);
    for name in key.names() {
        let name = os_string(name)?;
        let mut parts = Path::new(&name).components();
        if !matches!(
            (parts.next(), parts.next()),
            (Some(Component::Normal(_)), None)
        ) {
            return None;
        }
        path.push(name);
    }
    Some(path)
}

#[cfg(unix)]
#[allow(
    clippy::unnecessary_wraps,
    reason = "one signature with the Windows twin, which can refuse a part"
)]
fn os_string(bytes: &[u8]) -> Option<OsString> {
    use std::os::unix::ffi::OsStrExt as _;
    Some(std::ffi::OsStr::from_bytes(bytes).to_owned())
}

// shortcut: a non-UTF-8 part (WTF-8 on Windows) is refused; decode WTF-8 when
// a key from a Windows path conversion can carry one (#3707).
#[cfg(not(unix))]
fn os_string(bytes: &[u8]) -> Option<OsString> {
    std::str::from_utf8(bytes).ok().map(OsString::from)
}
