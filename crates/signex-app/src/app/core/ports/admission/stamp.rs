//! Stamping the scope of an admitted command (ADR-0006 N12: "Admission
//! stamps an `EffectScope`… and `perform` passes it to every port call";
//! ADR-0008 D5, D7). The decision comes first; only an Allow is stamped,
//! over the roots bound so far, at the newest bind epoch.

use std::fmt;

use signex_commands::admission::{Decision, ScopeRefusal, ScopeTarget, Subject};
use signex_commands::permission::PermissionVerdict;
use signex_io::EffectScope;

use super::{Action, Admission, Admitted, EffectTarget, ModeFacts};
use crate::app::core::ports::effect::IssueRefused;
use crate::app::core::project_id::ProjectId;

/// Why a command was not stamped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NotAdmitted {
    /// The decision was Ask or Deny, with its rule.
    Decided(Decision),
    /// The decision allowed it, but no scope can be stamped yet.
    Scope(ScopeRefusal),
    /// Its stamp was made, but the effect names a key outside it.
    Issue(IssueRefused),
}

impl fmt::Display for NotAdmitted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Decided(decision) => write!(f, "not admitted ({})", decision.rule.name()),
            Self::Scope(refusal) => refusal.fmt(f),
            Self::Issue(refused) => refused.fmt(f),
        }
    }
}

impl Admission {
    /// Admit a command of `action` for `subject` on `project`, whose effects
    /// reach `target` and touch only `on`: the decision, then the scope over
    /// the bound roots, stamped with `on` so no effect of it touches another
    /// key.
    pub(crate) fn admit(
        &self,
        subject: &Subject,
        action: &Action,
        mode: Option<&ModeFacts>,
        project: Option<ProjectId>,
        target: ScopeTarget,
        on: EffectTarget,
    ) -> Result<Admitted, NotAdmitted> {
        let decision = self.decide(subject, action, mode);
        if decision.verdict != PermissionVerdict::Allow {
            return Err(NotAdmitted::Decided(decision));
        }
        // The service's rows stamp no scope until their places are bound.
        let (
            Action::Row {
                capability: Some(capability),
                ..
            },
            Some(actor),
        ) = (*action, subject.actor())
        else {
            return Err(NotAdmitted::Scope(ScopeRefusal::ServiceRowsNotBound));
        };
        let confine = self
            .confine
            .confine(subject, target, &self.roots.confine_roots(project))
            .map_err(NotAdmitted::Scope)?;
        let scope = EffectScope::new(subject.origin(), actor.clone(), confine, self.roots.epoch());
        Ok(Admitted::stamp(scope, capability, on))
    }

    /// The store roots bound so far, read-only: only admission changes
    /// them (`root_grants.rs`).
    #[cfg(test)]
    pub(crate) fn roots(&self) -> &super::BoundRoots {
        &self.roots
    }
}
