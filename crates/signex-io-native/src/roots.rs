//! `NativeRoots`: the `StoreRoots` port over the shared [`ScopedFs`]. A bind
//! opens the folder off the caller's thread (the runner's worker) and holds
//! it; the store's own epoch orders every bind.

use std::sync::Arc;

use signex_io::{BindOutcome, BindRefusal, EffectScope, Failure, Reply, StoreKey, StoreRoots};
use signex_io_platform_fs::ConfineKind;

use crate::{RootRefused, ScopedFs};

/// The native root store: binds and releases the roots of `fs`.
#[derive(Debug, Clone)]
pub struct NativeRoots {
    fs: Arc<ScopedFs>,
}

impl NativeRoots {
    pub fn new(fs: Arc<ScopedFs>) -> Self {
        Self { fs }
    }
}

impl StoreRoots for NativeRoots {
    fn bind(&self, scope: &EffectScope, root: StoreKey, reply: Reply<BindOutcome>) {
        if !scope.confine().read().contains(&root) {
            return reply.send(BindOutcome::Refused(BindRefusal::RefusedReference));
        }
        reply.send(outcome(self.fs.bind(root)));
    }

    /// Releases only the bind made at `scope.epoch()`: a stale stamp, or
    /// one for another holder's bind, releases nothing.
    fn release(&self, scope: &EffectScope, root: StoreKey, reply: Reply<bool>) {
        let inside = scope.confine().read().contains(&root);
        reply.send(inside && self.fs.release(&root, scope.epoch()));
    }

    /// Moves only the bind of `from` made at `scope.epoch()`.
    fn rebind(&self, scope: &EffectScope, from: StoreKey, to: StoreKey, reply: Reply<BindOutcome>) {
        let read = scope.confine().read();
        if !read.contains(&from) || !read.contains(&to) {
            return reply.send(BindOutcome::Refused(BindRefusal::RefusedReference));
        }
        reply.send(outcome(self.fs.rebind(&from, scope.epoch(), to)));
    }
}

fn outcome(bound: Result<signex_io::BindEpoch, RootRefused>) -> BindOutcome {
    match bound {
        Ok(epoch) => BindOutcome::Bound { epoch },
        Err(refused) => BindOutcome::Refused(refusal(&refused)),
    }
}

/// The port's refusal of a root `ScopedFs` could not open. The block's own
/// kind decides first, so a volume without stable identity is named as one
/// whatever its file system is called.
pub(crate) fn refusal(refused: &RootRefused) -> BindRefusal {
    if refused.another_folder {
        return BindRefusal::AnotherFolder;
    }
    match refused.cause {
        Some(ConfineKind::NoStableIdentity) => BindRefusal::NoStableIdentity,
        Some(ConfineKind::NotAFile) => BindRefusal::NotAFolder,
        _ => match &refused.failure {
            Failure::NotFound | Failure::MissingParentDir => BindRefusal::NotFound,
            Failure::PermissionNeeded(cause) => BindRefusal::PermissionNeeded(cause.clone()),
            Failure::RefusedReference => BindRefusal::RefusedReference,
            Failure::UnsupportedKey => BindRefusal::UnsupportedKey,
            Failure::Io(cause) | Failure::ReadOnly(cause) => BindRefusal::Io(cause.clone()),
            other => BindRefusal::Io(format!("{other:?}")),
        },
    }
}
