//! `Admitted`: what admission stamps for one admitted command (ADR-0006 N12,
//! "Admission stamps an `EffectScope`… `perform` passes it to every port
//! call"). Only admission makes one: its fields are private to this module
//! and its constructors to `admission`, so neither a job, a shell nor a
//! binary built on this crate can mint a scope or a capability of its own.
//! It carries exactly one command's stamped scope, the capability of its
//! row and what it was stamped for, nothing more, so it is no standing
//! authority.

use signex_commands::capability::Capability;
use signex_io::EffectScope;

/// What a stamp was made for. A root's lifecycle (bind, release, rebind)
/// is stamped only by a person's grant (`Admission::admit_bind` and its
/// siblings), never by a command's admission, so no command stamp, an
/// agent's included, can release or move a root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Purpose {
    /// An admitted command's effects.
    Command,
    /// A store root's bind, release or rebind.
    RootLifecycle,
}

/// The scope and the row capability admission stamped for one command.
/// `perform` takes the scope from here and `Effect::issue` checks the
/// capability and the purpose, so an effect runs only within what was
/// admitted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Admitted {
    scope: EffectScope,
    capability: Capability,
    purpose: Purpose,
}

impl Admitted {
    /// Admission's stamp of a command; nothing outside `admission` calls it.
    pub(super) fn stamp(scope: EffectScope, capability: Capability) -> Self {
        Self {
            scope,
            capability,
            purpose: Purpose::Command,
        }
    }

    /// Admission's stamp of a person's root grant: it reads nothing and
    /// writes nothing, and only a root effect issues under it.
    pub(super) fn stamp_root_lifecycle(scope: EffectScope) -> Self {
        Self {
            scope,
            capability: Capability::Read,
            purpose: Purpose::RootLifecycle,
        }
    }

    pub(crate) fn scope(&self) -> &EffectScope {
        &self.scope
    }

    /// The capability of the admitted command's row (ADR-0008 D7).
    pub(crate) fn capability(&self) -> Capability {
        self.capability
    }

    pub(crate) fn purpose(&self) -> Purpose {
        self.purpose
    }

    /// A command stamp for the effect tests, which test `perform` apart
    /// from admission.
    #[cfg(test)]
    pub(crate) fn for_effect_tests(scope: EffectScope, capability: Capability) -> Self {
        Self::stamp(scope, capability)
    }

    /// A root-lifecycle stamp for the effect tests.
    #[cfg(test)]
    pub(crate) fn root_lifecycle_for_tests(scope: EffectScope) -> Self {
        Self::stamp_root_lifecycle(scope)
    }
}
