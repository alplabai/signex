//! `BindCompletion`: what a root store answered to one bind or rebind, as
//! `perform` hands it back. Only `perform` makes one (its constructor is
//! visible to the core's ports alone), and admission records a binding only
//! from one, so no other code can record a root or an epoch the store never
//! handed out. It names the holder it was issued for, so one project's
//! completion is never recorded as another's.

use signex_io::{BindEpoch, BindOutcome, BindRefusal, StoreKey};

use crate::app::core::project_id::ProjectId;

/// Whom a bind holds its root for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindHolder {
    /// An open project's folder.
    Project(ProjectId),
    /// A run's folder or one of its allowed roots, bound at its start.
    Run,
    /// The folder of a document in no open project, or of a Save As's
    /// target, held while the document stays open or the save runs.
    Loose,
}

/// The root a bind or rebind was for, whom for, and the store's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindCompletion {
    holder: BindHolder,
    root: StoreKey,
    outcome: BindOutcome,
}

impl BindCompletion {
    /// `perform`'s record of the store's answer for `root`, held for
    /// `holder`.
    pub(in crate::app::core::ports) fn of(
        holder: BindHolder,
        root: StoreKey,
        outcome: BindOutcome,
    ) -> Self {
        Self {
            holder,
            root,
            outcome,
        }
    }

    /// Whom the bind was issued for.
    pub(super) fn holder(&self) -> BindHolder {
        self.holder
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
    pub(crate) fn for_tests(holder: BindHolder, root: StoreKey, outcome: BindOutcome) -> Self {
        Self::of(holder, root, outcome)
    }
}
