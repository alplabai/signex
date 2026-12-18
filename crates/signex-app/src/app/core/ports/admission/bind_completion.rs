//! `BindCompletion`: what a root store answered to one bind or rebind, as
//! `perform` hands it back. Only `perform` makes one (its constructor is
//! visible to the core's ports alone), and admission records a binding only
//! from one, so no other code can record a root or an epoch the store never
//! handed out.

use signex_io::{BindEpoch, BindOutcome, BindRefusal, StoreKey};

/// The root a bind or rebind was for, and the store's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindCompletion {
    root: StoreKey,
    outcome: BindOutcome,
}

impl BindCompletion {
    /// `perform`'s record of the store's answer for `root`.
    pub(in crate::app::core::ports) fn of(root: StoreKey, outcome: BindOutcome) -> Self {
        Self { root, outcome }
    }

    /// The root the bind was for.
    pub(crate) fn root(&self) -> &StoreKey {
        &self.root
    }

    /// The epoch the store bound the root at, if it did.
    pub(super) fn epoch(&self) -> Option<BindEpoch> {
        match self.outcome {
            BindOutcome::Bound { epoch } => Some(epoch),
            _ => None,
        }
    }

    /// Why the store did not bind the root, if it did not.
    pub(crate) fn refusal(&self) -> Option<&BindRefusal> {
        match &self.outcome {
            BindOutcome::Refused(refusal) => Some(refusal),
            _ => None,
        }
    }

    /// A completion as a test's store would answer.
    #[cfg(test)]
    pub(crate) fn for_tests(root: StoreKey, outcome: BindOutcome) -> Self {
        Self::of(root, outcome)
    }
}
