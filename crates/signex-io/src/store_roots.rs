//! The port that binds the store roots a confine names (write-ledger.md, B7:
//! the configurator opens each confine root when it grants it). A root is
//! bound when its project opens, or a loose document opens or a run starts,
//! before the first access through it, and released when that ends. Every
//! bind hands out a new [`BindEpoch`]; a scope stamped before it never
//! reaches the new binding. Completion-style like every driven port.

use std::fmt;

use crate::{BindEpoch, EffectScope, Reply, StoreKey};

/// What binding a root came to.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum BindOutcome {
    /// The root is held; scopes stamped at `epoch` or later reach it.
    Bound {
        epoch: BindEpoch,
    },
    Refused(BindRefusal),
}

/// Why a root was not bound. The store decides from what the folder's volume
/// verifiably offers, never from a file-system name.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum BindRefusal {
    /// The volume keeps no stable identity for the folder (on some FAT32,
    /// exFAT, network, NAS, WSL and virtual-machine shares), so a later
    /// access could not prove it is the same folder. Work on a local copy.
    NoStableIdentity,
    /// Nothing is at the key.
    NotFound,
    /// Something other than a folder is at the key.
    NotAFolder,
    /// The platform withholds access; the platform's words.
    PermissionNeeded(String),
    /// The key lies outside the scope the bind was admitted for, or the
    /// folder at a rename's new key is not the bound one.
    RefusedReference,
    /// This platform cannot name the key.
    UnsupportedKey,
    /// Any other failure; the platform's words.
    Io(String),
}

impl fmt::Display for BindRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoStableIdentity => f.write_str(
                "its drive cannot prove a folder is the same one from one access to the next",
            ),
            Self::NotFound => f.write_str("the folder is not there"),
            Self::NotAFolder => f.write_str("it is not a folder"),
            Self::PermissionNeeded(cause) => write!(f, "access is not permitted: {cause}"),
            Self::RefusedReference => f.write_str("it lies outside what this open may reach"),
            Self::UnsupportedKey => f.write_str("this system cannot name it"),
            Self::Io(cause) => f.write_str(cause),
        }
    }
}

/// Binding and releasing the store roots confines name.
pub trait StoreRoots: Send + Sync {
    /// Open and hold `root`, which must be a read root of `scope`, in place
    /// of any binding it had.
    fn bind(&self, scope: &EffectScope, root: StoreKey, reply: Reply<BindOutcome>);

    /// Stop holding `root`, which must be a read root of `scope`: later
    /// access under it is refused. Whether it was held; `false` too for a
    /// root outside the scope, which stays held.
    fn release(&self, scope: &EffectScope, root: StoreKey, reply: Reply<bool>);

    /// After a rename the person authorised, hold the folder now at `to`
    /// only when it is the folder bound at `from`; `from` is released. `to`
    /// must be a read root of `scope`.
    fn rebind(&self, scope: &EffectScope, from: StoreKey, to: StoreKey, reply: Reply<BindOutcome>);
}

#[cfg(test)]
mod tests {
    use super::BindRefusal;

    #[test]
    fn a_volume_without_stable_identity_says_so_in_words() {
        let text = BindRefusal::NoStableIdentity.to_string();
        assert!(text.contains("same one"), "{text}");
    }
}
