//! `Admitted`: what admission stamps for one admitted command (ADR-0006 N12,
//! "Admission stamps an `EffectScope`… `perform` passes it to every port
//! call"). Only admission makes one: its fields are private to this module
//! and its constructor to `admission`, so neither a job, a shell nor a
//! binary built on this crate can mint a scope or a capability of its own.
//! It carries exactly one command's stamped scope and the capability of its
//! row, nothing more, so it is no standing authority.

use signex_commands::capability::Capability;
use signex_io::EffectScope;

/// The scope and the row capability admission stamped for one command.
/// `perform` takes the scope from here and `Effect::issue` checks the
/// capability, so an effect runs only within what was admitted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Admitted {
    scope: EffectScope,
    capability: Capability,
}

impl Admitted {
    /// Admission's stamp; nothing outside `admission` calls it.
    pub(super) fn stamp(scope: EffectScope, capability: Capability) -> Self {
        Self { scope, capability }
    }

    pub(crate) fn scope(&self) -> &EffectScope {
        &self.scope
    }

    /// The capability of the admitted command's row (ADR-0008 D7).
    pub(crate) fn capability(&self) -> Capability {
        self.capability
    }

    /// A stamp for the effect tests, which test `perform` apart from
    /// admission.
    #[cfg(test)]
    pub(crate) fn for_effect_tests(scope: EffectScope, capability: Capability) -> Self {
        Self::stamp(scope, capability)
    }
}
