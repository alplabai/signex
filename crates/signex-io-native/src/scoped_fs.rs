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

use signex_io::{BindEpoch, EffectScope, Failure, StoreKey};
use signex_io_platform_fs::{ConfineError, ConfineKind, Root};

/// The confine roots the configurator opened and holds, each under its key
/// with the epoch it was bound at.
#[derive(Debug, Default)]
pub struct ScopedFs {
    roots: RwLock<Held>,
}

/// The held roots and the last epoch handed out.
#[derive(Debug, Default)]
struct Held {
    last: u64,
    roots: Vec<HeldRoot>,
}

/// One key's root and the epoch of each bind still holding it: two projects
/// in one folder each hold it, and it goes only when the last holder
/// releases it. A scope reaches it when stamped at or after its oldest live
/// holder, so a scope from before the key was last unheld never does; a
/// scope tied to one holder's bind reaches it only while that bind holds it.
#[derive(Debug)]
struct HeldRoot {
    key: StoreKey,
    root: Arc<Root>,
    holders: BTreeSet<BindEpoch>,
}

impl HeldRoot {
    /// Whether a scope stamped at `epoch` reaches this root.
    fn reached_at(&self, epoch: BindEpoch) -> bool {
        self.holders.first().is_some_and(|oldest| *oldest <= epoch)
    }

    /// Whether `scope` reaches this root: stamped at or after its oldest
    /// live holder and, for a scope tied to one bind of this key, while
    /// that bind still holds it (ADR-0008 D4, the co-holder criterion).
    fn reached_by(&self, scope: &EffectScope) -> bool {
        let pinned = scope
            .holder()
            .is_none_or(|(root, holder)| *root != self.key || self.holders.contains(&holder));
        pinned && self.reached_at(scope.epoch())
    }
}

impl Held {
    /// Hold `root` under `key` for a new holder at a new epoch. A key held
    /// already keeps the folder it holds: a bind that opened another folder
    /// there (one moved in after the first bind) is refused, so it never
    /// takes over the other holders' root.
    fn hold(&mut self, key: StoreKey, root: Root) -> Result<BindEpoch, RootRefused> {
        if let Some(held) = self.roots.iter().find(|held| held.key == key)
            && !held.root.is_same_folder(&root)
        {
            return Err(RootRefused::another_folder(key));
        }
        self.last += 1;
        let epoch = BindEpoch::new(self.last);
        match self.roots.iter_mut().find(|held| held.key == key) {
            Some(held) => {
                held.holders.insert(epoch);
            }
            None => self.roots.push(HeldRoot {
                key,
                root: Arc::new(root),
                holders: BTreeSet::from([epoch]),
            }),
        }
        Ok(epoch)
    }

    /// Drop the holder bound at `epoch` from `key`; the root goes with its
    /// last holder. Whether `epoch` held `key`.
    fn drop_holder(&mut self, key: &StoreKey, epoch: BindEpoch) -> bool {
        let Some(at) = self
            .roots
            .iter()
            .position(|held| held.key == *key && held.holders.contains(&epoch))
        else {
            return false;
        };
        let emptied = self.roots.get_mut(at).is_some_and(|held| {
            held.holders.remove(&epoch);
            held.holders.is_empty()
        });
        if emptied {
            self.roots.swap_remove(at);
        }
        true
    }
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
    /// Another holder holds this key, and a different folder now sits at
    /// it than the one held.
    pub another_folder: bool,
}

impl RootRefused {
    fn new(key: StoreKey, failure: Failure) -> Self {
        Self {
            key,
            failure,
            cause: None,
            another_folder: false,
        }
    }

    /// A different folder at a key another holder holds.
    fn another_folder(key: StoreKey) -> Self {
        Self {
            another_folder: true,
            ..Self::new(key, Failure::RefusedReference)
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

/// Why no held root of a scope's confine holds a key.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Miss {
    /// The key lies under no root the confine grants, or under a granted
    /// root held only by a bind newer than the scope.
    Outside,
    /// The key lies under a root the confine grants, and no bind holds it.
    Unbound,
    /// Any other failure.
    Failed(Failure),
}

impl Miss {
    /// The failure the document store says: an unbound root is not told
    /// apart from a key outside the confine.
    fn refused(self) -> Failure {
        match self {
            Self::Outside | Self::Unbound => Failure::RefusedReference,
            Self::Failed(failure) => failure,
        }
    }

    /// The failure the artifact sink says: an unbound granted root is
    /// `NotBound`.
    fn named(self) -> Failure {
        match self {
            Self::Outside => Failure::RefusedReference,
            Self::Unbound => Failure::NotBound,
            Self::Failed(failure) => failure,
        }
    }
}

/// The held root a key is confined to, and the key's path.
#[derive(Debug, Clone)]
pub struct Scoped {
    root: Arc<Root>,
    root_key: StoreKey,
    path: PathBuf,
}

impl Scoped {
    /// The held root the key lies under.
    #[must_use]
    pub fn root(&self) -> &Root {
        &self.root
    }

    /// The key the held root was bound under.
    #[must_use]
    pub fn root_key(&self) -> &StoreKey {
        &self.root_key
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
    ///
    /// The epoch the root is bound at: a scope stamped before it does not
    /// reach the root, so a stale scope never uses a new binding.
    pub fn bind(&self, key: StoreKey) -> Result<BindEpoch, RootRefused> {
        let root = open_root(&key)?;
        self.write_roots().hold(key, root)
    }

    /// The root held for `key` itself, opened and bound when nothing holds
    /// it yet: a store's own folder, which no effect's confine names and
    /// which may be made after the start. A root held once is never opened
    /// by its path again. Only for a `ScopedFs` its store shares with no
    /// other port.
    ///
    /// # Errors
    ///
    /// As [`ScopedFs::bind`] says.
    pub(crate) fn own_root(&self, key: &StoreKey) -> Result<Arc<Root>, RootRefused> {
        if let Some(root) = self.held_root(key) {
            return Ok(root);
        }
        self.bind(key.clone())?;
        self.held_root(key)
            .ok_or_else(|| RootRefused::new(key.clone(), Failure::NotBound))
    }

    fn held_root(&self, key: &StoreKey) -> Option<Arc<Root>> {
        let held = self.read_roots();
        let bound = held.roots.iter().find(|bound| bound.key == *key)?;
        Some(Arc::clone(&bound.root))
    }

    /// Release the bind of `key` made at `epoch`: when it was the last bind
    /// holding `key`, later reads and writes under it are refused; another
    /// holder's bind keeps it. A [`Scoped`] handed out before keeps its root
    /// until it is dropped. Whether the bind at `epoch` held `key`; a stale
    /// or unknown epoch releases nothing.
    pub fn release(&self, key: &StoreKey, epoch: BindEpoch) -> bool {
        self.write_roots().drop_holder(key, epoch)
    }

    /// Move the bind of `from` made at `epoch` to `to` after a rename the
    /// configurator authorized: the folder at `to` is opened and taken only
    /// when it is the folder bound for `from` (same identity), and that bind
    /// of `from` is released (another holder's bind of `from` stays).
    ///
    /// # Errors
    ///
    /// [`RootRefused`] for `to`: no bind of `from` at `epoch`, or another
    /// folder at `to` (`RefusedReference`); a key with no local path, or a
    /// folder that cannot be opened, as [`ScopedFs::bind`] says. Nothing
    /// changes.
    ///
    /// The epoch `to` is bound at, as [`ScopedFs::bind`] hands out.
    pub fn rebind(
        &self,
        from: &StoreKey,
        epoch: BindEpoch,
        to: StoreKey,
    ) -> Result<BindEpoch, RootRefused> {
        let moved = open_root(&to)?;
        let mut held = self.write_roots();
        let same = held.roots.iter().any(|root| {
            root.key == *from && root.holders.contains(&epoch) && root.root.is_same_folder(&moved)
        });
        if !same {
            return Err(RootRefused::new(to, Failure::RefusedReference));
        }
        let moved_at = held.hold(to, moved)?;
        held.drop_holder(from, epoch);
        Ok(moved_at)
    }

    /// The held root of `scope`'s read confine that holds `key`.
    ///
    /// # Errors
    ///
    /// As [`ScopedFs::for_write`], for the read confine.
    pub fn for_read(&self, scope: &EffectScope, key: &StoreKey) -> Result<Scoped, Failure> {
        self.under(scope.confine().read(), scope, key)
            .map_err(Miss::refused)
    }

    /// As [`ScopedFs::for_read`], but `NotBound` for a key under a root the
    /// scope's read confine grants that no bind holds now; any other miss
    /// stays `RefusedReference`, so nothing is said about a root outside
    /// the confine.
    ///
    /// # Errors
    ///
    /// As [`ScopedFs::for_write_or_unbound`], for the read confine.
    pub fn for_read_or_unbound(
        &self,
        scope: &EffectScope,
        key: &StoreKey,
    ) -> Result<Scoped, Failure> {
        self.under(scope.confine().read(), scope, key)
            .map_err(Miss::named)
    }

    /// As [`ScopedFs::for_write`], but `NotBound` for a key under a root the
    /// scope's write confine grants that no bind holds now (Hakan
    /// 2026-12-20, write-ledger.md "Why a write failed").
    ///
    /// # Errors
    ///
    /// `NotBound` as above; `RefusedReference` for a key outside the
    /// confine, or under a granted root held only by a bind newer than the
    /// scope; `UnsupportedKey` for one this platform cannot name.
    pub fn for_write_or_unbound(
        &self,
        scope: &EffectScope,
        key: &StoreKey,
    ) -> Result<Scoped, Failure> {
        self.under(scope.confine().write(), scope, key)
            .map_err(Miss::named)
    }

    /// The held root of `scope`'s write confine that holds `key`.
    ///
    /// # Errors
    ///
    /// `RefusedReference` for a key under none of the confine's roots the
    /// configurator opened at or before the scope's epoch; `UnsupportedKey`
    /// for one this platform cannot name.
    pub fn for_write(&self, scope: &EffectScope, key: &StoreKey) -> Result<Scoped, Failure> {
        self.under(scope.confine().write(), scope, key)
            .map_err(Miss::refused)
    }

    /// The held root, among `granted`, that holds `key`: the deepest of the
    /// granted roots the key lies under that `scope` reaches
    /// ([`HeldRoot::reached_by`]).
    fn under(
        &self,
        granted: &BTreeSet<StoreKey>,
        scope: &EffectScope,
        key: &StoreKey,
    ) -> Result<Scoped, Miss> {
        let held = self.read_roots();
        let covering: Vec<&StoreKey> = granted
            .iter()
            .filter(|root| key.starts_with(root))
            .collect();
        let bound: Vec<&HeldRoot> = covering
            .iter()
            .filter_map(|root| held.roots.iter().find(|bound| bound.key == **root))
            .collect();
        let (root, root_key) = bound
            .iter()
            .filter(|bound| bound.reached_by(scope))
            .max_by_key(|bound| bound.key.names().len())
            .map(|bound| (Arc::clone(&bound.root), bound.key.clone()))
            .ok_or(match (covering.is_empty(), bound.is_empty()) {
                // Granted, and no bind holds any granted root over the key.
                (false, true) => Miss::Unbound,
                _ => Miss::Outside,
            })?;
        let path = path_of(key).ok_or(Miss::Failed(Failure::UnsupportedKey))?;
        Ok(Scoped {
            root,
            root_key,
            path,
        })
    }

    // A poisoned lock only means a panic elsewhere while it was held; the
    // list it guards is whole after every step, so it is used as it is.
    fn read_roots(&self) -> RwLockReadGuard<'_, Held> {
        self.roots.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write_roots(&self) -> RwLockWriteGuard<'_, Held> {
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
        another_folder: false,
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
pub(crate) fn path_of(key: &StoreKey) -> Option<PathBuf> {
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

/// The real path of `key`, links followed, for a name made from it; nothing
/// there is opened. The path the key names when it does not resolve.
pub(crate) fn real_path_of(key: &StoreKey) -> Option<PathBuf> {
    let path = path_of(key)?;
    Some(std::fs::canonicalize(&path).unwrap_or(path))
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
