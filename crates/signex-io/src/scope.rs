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

/// What admission stamps on an effect and `perform` passes to every port
/// call. No capability field: the capability is an input to admission, and
/// adapters never decide permissions (ADR-0008 D4).
///
/// Built only through the constructors:
///
/// ```
/// use signex_io::{ActorId, Confine, EffectScope, OriginClass, StoreKey};
/// let root = StoreKey::root("/").unwrap();
/// let confine = Confine::new([root.clone()], [root]).unwrap();
/// let _ = EffectScope::new(OriginClass::Person, ActorId::default_local(), confine);
/// ```
///
/// never as struct literals:
///
/// ```compile_fail
/// use signex_io::{ActorId, Confine, EffectScope, OriginClass, StoreKey};
/// let root = StoreKey::root("/").unwrap();
/// let confine = Confine::new([root.clone()], [root]).unwrap();
/// let _ = EffectScope { origin: OriginClass::Person, actor: ActorId::default_local(), confine };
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
}

impl EffectScope {
    pub fn new(origin: OriginClass, actor: ActorId, confine: Confine) -> Self {
        Self {
            origin,
            actor,
            confine,
        }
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
    assert_send_sync::<EffectScope>();
};

#[cfg(test)]
mod tests;
