//! Stamping the scope of an admitted command (ADR-0006 N12: "Admission
//! stamps an `EffectScope`… and `perform` passes it to every port call";
//! ADR-0008 D5, D7). The decision comes first; only an Allow is stamped,
//! over the roots bound so far, at the newest bind epoch.

use std::fmt;

use signex_commands::admission::{Decision, RuleId, ScopeRefusal, ScopeTarget, Subject};
use signex_commands::capability::Capability;
use signex_commands::permission::PermissionVerdict;
use signex_io::{Confine, EffectScope, OriginClass, StoreKey};

use super::{Action, Admission, Admitted, BoundRoots, ModeFacts};
use crate::app::core::project_id::ProjectId;

/// Why a command was not stamped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NotAdmitted {
    /// The decision was Ask or Deny, with its rule.
    Decided(Decision),
    /// The decision allowed it, but no scope can be stamped yet.
    Scope(ScopeRefusal),
}

impl fmt::Display for NotAdmitted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Decided(decision) => write!(f, "not admitted ({})", decision.rule.name()),
            Self::Scope(refusal) => refusal.fmt(f),
        }
    }
}

impl Admission {
    /// Admit a command of `action` for `subject` on `project`, whose effects
    /// reach `target`: the decision, then the scope over the bound roots.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "Stage C's save is the first command it admits")
    )]
    pub(crate) fn admit(
        &self,
        subject: &Subject,
        action: &Action,
        mode: Option<&ModeFacts>,
        project: Option<ProjectId>,
        target: ScopeTarget,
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
        Ok(Admitted::stamp(scope, capability))
    }

    /// Admit binding `root` at a person's trusted open: the bind reaches
    /// that root alone and reads only. An agent never binds a root, so its
    /// reach is never widened by a root it named.
    pub(crate) fn admit_bind(
        &self,
        subject: &Subject,
        root: StoreKey,
    ) -> Result<Admitted, NotAdmitted> {
        self.subject_step(subject)
            .map_err(|rule| NotAdmitted::Decided(Decision::deny(rule)))?;
        let (OriginClass::Person, Some(actor)) = (subject.origin(), subject.actor()) else {
            return Err(NotAdmitted::Decided(Decision::deny(RuleId::PersonOnly)));
        };
        let confine = Confine::new([root.clone()], [root])
            .map_err(|error| NotAdmitted::Scope(ScopeRefusal::Confine(error)))?;
        let scope = EffectScope::new(
            OriginClass::Person,
            actor.clone(),
            confine,
            self.roots.epoch(),
        );
        Ok(Admitted::stamp(scope, Capability::Read))
    }

    /// The store roots bound so far.
    #[cfg(test)]
    pub(crate) fn roots(&self) -> &BoundRoots {
        &self.roots
    }

    /// The bindings, for a bind's completion and a project's close.
    pub(crate) fn roots_mut(&mut self) -> &mut BoundRoots {
        &mut self.roots
    }
}
