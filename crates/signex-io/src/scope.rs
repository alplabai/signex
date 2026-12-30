//! The scope admission stamps on an effect (ADR-0006, "Admission and confine
//! (N12)", as amended by ADR-0008 D4/D5): who acts, for whom, and which store
//! roots the effect may read and write. Types only (ADR-0008 SS-0a); nothing
//! builds or reads a scope yet.

use std::collections::BTreeSet;
use std::fmt;

use crate::{ExtensionId, StoreKey};

/// The acting user: an opaque value, compared by equality only. On a shell
/// that serves several people it is the service's internal id, never an
/// identity provider's subject or an email (ADR-0008 D4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActorId {
    id: Actor,
}

/// The default id is its own case, so no opaque text can equal it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Actor {
    Default,
    Opaque(String),
}

impl ActorId {
    /// The default id: the one person of the desktop, the CLI and tests. It
    /// enters only through `signex_commands::admission::unrestricted()`
    /// (ADR-0008 D4; `scripts/check_unrestricted_users.sh`).
    pub fn default_local() -> Self {
        Self { id: Actor::Default }
    }

    /// An id a policy source names. Never the default id, whatever the
    /// text; `None` for empty text.
    pub fn opaque(id: impl Into<String>) -> Option<Self> {
        let id = id.into();
        (!id.is_empty()).then_some(Self {
            id: Actor::Opaque(id),
        })
    }

    pub fn is_default(&self) -> bool {
        self.id == Actor::Default
    }
}

/// The class of the caller, the projection of the app's `Origin` that a
/// port can name.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OriginClass {
    /// A person at a person transport.
    Person,
    /// An agent acting for the acting user.
    Agent,
    /// An extension, by its id.
    Extension { id: ExtensionId },
    /// The core's own policy and timer adapters, presenting the handle the
    /// core issued (ADR-0008 D3). Not a member; no acting user. This value
    /// carries no authority: only `ServiceCheck::accepts` in
    /// `signex_commands::admission` decides that a call is the core's
    /// service.
    Service,
}

/// The store roots an effect may read and write. Both sets are non-empty and
/// every write root lies within a read root. There is no unconfined value:
/// the whole store is the root the configurator bound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confine {
    read: BTreeSet<StoreKey>,
    write: BTreeSet<StoreKey>,
}

/// Why roots cannot make a [`Confine`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfineError {
    EmptyRead,
    EmptyWrite,
    /// This write root lies under no read root.
    WriteOutsideRead(StoreKey),
}

impl fmt::Display for ConfineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyRead => f.write_str("a confine needs at least one read root"),
            Self::EmptyWrite => f.write_str("a confine needs at least one write root"),
            Self::WriteOutsideRead(key) => {
                write!(f, "write root {key} lies outside every read root")
            }
        }
    }
}

impl std::error::Error for ConfineError {}

impl Confine {
    pub fn new(
        read: impl IntoIterator<Item = StoreKey>,
        write: impl IntoIterator<Item = StoreKey>,
    ) -> Result<Self, ConfineError> {
        let read: BTreeSet<StoreKey> = read.into_iter().collect();
        let write: BTreeSet<StoreKey> = write.into_iter().collect();
        if read.is_empty() {
            return Err(ConfineError::EmptyRead);
        }
        if write.is_empty() {
            return Err(ConfineError::EmptyWrite);
        }
        if let Some(outside) = write
            .iter()
            .find(|root| !read.iter().any(|prefix| root.starts_with(prefix)))
        {
            return Err(ConfineError::WriteOutsideRead(outside.clone()));
        }
        Ok(Self { read, write })
    }

    pub fn read(&self) -> &BTreeSet<StoreKey> {
        &self.read
    }

    pub fn write(&self) -> &BTreeSet<StoreKey> {
        &self.write
    }
}

/// When a store root was bound: a number the root store hands out, rising
/// with every bind (`StoreRoots`). A scope reaches only roots bound at or
/// before its own epoch, so work admitted before a root was bound again (a
/// project closed and reopened, a device plugged back in, a rename) never
/// reaches the new binding.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BindEpoch(u64);

impl BindEpoch {
    /// No root is bound yet: a scope at this epoch reaches nothing.
    pub const NONE: Self = Self(0);

    pub const fn new(epoch: u64) -> Self {
        Self(epoch)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

/// What admission stamps on an effect and `perform` passes to every port
/// call. No capability field: the capability is an input to admission, and
/// adapters never decide permissions (ADR-0008 D4). A port may build one (a
/// hosted store's conformance tests do); the core's `perform` takes only a
/// scope admission stamped (`Admitted` in the core).
///
/// Built only through the constructors:
///
/// ```
/// use signex_io::{ActorId, BindEpoch, Confine, EffectScope, OriginClass, StoreKey};
/// let root = StoreKey::root("/").unwrap();
/// let confine = Confine::new([root.clone()], [root]).unwrap();
/// let epoch = BindEpoch::new(1);
/// let _ = EffectScope::new(OriginClass::Person, ActorId::default_local(), confine, epoch);
/// ```
///
/// never as struct literals:
///
/// ```compile_fail
/// use signex_io::{ActorId, BindEpoch, Confine, EffectScope, OriginClass, StoreKey};
/// let root = StoreKey::root("/").unwrap();
/// let confine = Confine::new([root.clone()], [root]).unwrap();
/// let epoch = BindEpoch::new(1);
/// let _ = EffectScope { origin: OriginClass::Person, actor: ActorId::default_local(), confine, epoch };
/// ```
///
/// ```compile_fail
/// use signex_io::{Confine, StoreKey};
/// let root = StoreKey::root("/").unwrap();
/// let _ = Confine { read: [root.clone()].into(), write: [root].into() };
/// ```
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectScope {
    origin: OriginClass,
    actor: ActorId,
    confine: Confine,
    epoch: BindEpoch,
    holder: Option<Box<Holder>>,
    copies: CopyReach,
}

/// What a scope may do to recovery copies beyond its confine, which speaks
/// of the documents alone. Only a `RecoveryStore` reads it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CopyReach {
    /// Nothing more: the copy of a document the scope only reads is handed
    /// out and never changed.
    #[default]
    AsConfined,
    /// The copy of a document the scope reads is tidied too, though the
    /// scope does not write the document.
    TidiesRead,
    /// Every recorded move is listed and finished, and temp files are swept.
    /// The copy of one document is still reached through the confine alone.
    WholeStore,
}

/// The one bind a project-scoped scope was stamped for: its root and the
/// epoch of that bind (ADR-0008 D4, the co-holder criterion).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Holder {
    root: StoreKey,
    epoch: BindEpoch,
}

impl EffectScope {
    pub fn new(origin: OriginClass, actor: ActorId, confine: Confine, epoch: BindEpoch) -> Self {
        Self {
            origin,
            actor,
            confine,
            epoch,
            holder: None,
            copies: CopyReach::AsConfined,
        }
    }

    /// This scope with `reach` over recovery copies.
    #[must_use]
    pub fn reaching_copies(self, reach: CopyReach) -> Self {
        Self {
            copies: reach,
            ..self
        }
    }

    /// What the scope may do to recovery copies beyond its confine.
    pub fn copy_reach(&self) -> CopyReach {
        self.copies
    }

    /// This scope tied to the bind of `root` made at `holder`: it reaches
    /// `root` only while that bind holds it, never through another holder's
    /// bind of the same folder. The [`Self::epoch`] bound still applies.
    #[must_use]
    pub fn held_by(self, root: StoreKey, holder: BindEpoch) -> Self {
        Self {
            holder: Some(Box::new(Holder {
                root,
                epoch: holder,
            })),
            ..self
        }
    }

    /// The root and bind epoch this scope is tied to, if any.
    pub fn holder(&self) -> Option<(&StoreKey, BindEpoch)> {
        self.holder
            .as_ref()
            .map(|holder| (&holder.root, holder.epoch))
    }

    /// The newest root binding this scope may reach.
    pub fn epoch(&self) -> BindEpoch {
        self.epoch
    }

    pub fn origin(&self) -> &OriginClass {
        &self.origin
    }

    pub fn actor(&self) -> &ActorId {
        &self.actor
    }

    pub fn confine(&self) -> &Confine {
        &self.confine
    }
}

/// A scope crosses to the runner's thread with its effect and is shared by
/// the ports it is passed to (IO-1, `ports/effect/mod.rs`).
const fn assert_send_sync<T: Send + Sync>() {}
const _: () = {
    assert_send_sync::<StoreKey>();
    assert_send_sync::<ExtensionId>();
    assert_send_sync::<ActorId>();
    assert_send_sync::<OriginClass>();
    assert_send_sync::<Confine>();
    assert_send_sync::<BindEpoch>();
    assert_send_sync::<EffectScope>();
};

#[cfg(test)]
mod tests;
