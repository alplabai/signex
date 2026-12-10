//! Admission (ADR-0006, "Admission and confine (N12)"; ADR-0008 D3, D6, D7,
//! D8, D13): what the core holds about who may act, and the one pure decision
//! over a request's subject, its action and, for an agent on a channel that
//! can ask, its mode. Deny overrides, and the default is deny. The driving
//! adapter stamps the subject and passes it in; the core never stamps one.
//! The vocabulary is `signex_commands::admission`. Owed-work rollback and
//! journaling join in the later parts (#3720).

mod consent;
mod tickets;

use signex_commands::admission::{
    Ceiling, Decision, Membership, RuleId, ServiceCheck, ServiceHandle, Subject, is_session_wide,
};
use signex_commands::capability::{Capability, capability_of};
use signex_commands::catalog::CommandMetadata;
use signex_commands::permission::{AgentPermissionMode, PermissionVerdict, verdict};

pub(crate) use consent::{ConsentProof, ConsentRequest, FootprintRevision};
pub(crate) use tickets::ConsentTickets;

/// What admission holds for one core instance.
pub(crate) struct Admission {
    /// The membership with each member's ceiling; `None` denies every
    /// request with `no-ceiling` (D6).
    membership: Option<Membership>,
    /// Accepts only the service handle this core issued (D3).
    service: ServiceCheck,
}

/// What admission reads of the command asked for (D7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    /// The command has no catalog row.
    NoRow,
    /// Its row's capability (`None`: unclassified) and whether it is
    /// session-wide (D13).
    Row {
        capability: Option<Capability>,
        session_wide: bool,
    },
}

impl Action {
    /// The action of the row `meta`, or of no row.
    pub(crate) fn of(meta: Option<&CommandMetadata>) -> Self {
        meta.map_or(Self::NoRow, |meta| Self::Row {
            capability: capability_of(meta),
            session_wide: is_session_wide(meta.id),
        })
    }
}

/// An agent's mode on a channel that can ask the person (D8): the mode it
/// meets, whether its acting user and connection hold a session allowance
/// for the class, the core's proof that the request used a recorded answer
/// (its consent ticket was taken, D7), and whether it is owed work the mode
/// let in before (#3684).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ModeFacts {
    pub(crate) mode: AgentPermissionMode,
    pub(crate) allowance: bool,
    pub(crate) answered: Option<ConsentProof>,
    pub(crate) owed: bool,
}

impl Admission {
    /// The configurator's construction, with the core's one service handle
    /// for its policy and timer adapters.
    pub(crate) fn new(membership: Membership) -> (Self, ServiceHandle) {
        let service = ServiceCheck::default();
        let handle = service.handle();
        let admission = Self {
            membership: Some(membership),
            service,
        };
        (admission, handle)
    }

    /// The subject step alone (D6, D7): `Err(rule)` denies. The `answer`
    /// call is admitted by it like any call before its answer is recorded.
    pub(crate) fn subject_step(&self, subject: &Subject) -> Result<(), RuleId> {
        self.subject_ceiling(subject).map(|_| ())
    }

    /// Admission's decision. `mode` is `None` where no mode applies: the
    /// person, and a transport that narrowed the request itself (a headless
    /// run's policy) or already passed its mode (the socket after its gate).
    pub(crate) fn decide(
        &self,
        subject: &Subject,
        action: &Action,
        mode: Option<&ModeFacts>,
    ) -> Decision {
        let ceiling = match self.subject_ceiling(subject) {
            Ok(ceiling) => ceiling,
            Err(rule) => return Decision::deny(rule),
        };
        let capability = match *action {
            Action::NoRow => return Decision::deny(RuleId::NoCatalogRow),
            Action::Row {
                capability: None, ..
            } => return Decision::deny(RuleId::UnclassifiedRow),
            Action::Row {
                capability: Some(capability),
                session_wide,
            } => {
                if !ceiling.capabilities.contains(&capability) {
                    return Decision::deny(RuleId::OutsideCeiling);
                }
                if session_wide && !ceiling.session_wide {
                    return Decision::deny(RuleId::SessionWide);
                }
                capability
            }
        };
        match mode {
            None => Decision::allow(RuleId::CeilingHolds),
            Some(facts) => mode_decision(ceiling, capability, facts),
        }
    }

    /// The subject step: the acting user's ceiling, or the rule that denies.
    fn subject_ceiling(&self, subject: &Subject) -> Result<&Ceiling, RuleId> {
        let Some(membership) = &self.membership else {
            return Err(RuleId::NoCeiling);
        };
        if self.service.accepts(subject) {
            // No catalog command is a `Service` row (D7).
            return Err(RuleId::DefaultDeny);
        }
        match subject
            .actor()
            .and_then(|actor| membership.ceiling_of(actor))
        {
            None => Err(RuleId::NotAMember),
            Some(ceiling) if !ceiling.project_read => Err(RuleId::NoProjectRead),
            Some(ceiling) => Ok(ceiling),
        }
    }

    /// The subject step alone: `Some(rule)` denies.
    #[cfg(test)]
    pub(crate) fn subject_refusal(&self, subject: &Subject) -> Option<RuleId> {
        self.subject_ceiling(subject).err()
    }

    /// A core that never got its policy, or a restarted one before its
    /// first snapshot (D21).
    #[cfg(test)]
    pub(crate) fn forget_membership(&mut self) {
        self.membership = None;
    }
}

/// D8: the mode, clamped to the ceiling's most trusting mode, decides for
/// the capability's permission class.
fn mode_decision(ceiling: &Ceiling, capability: Capability, facts: &ModeFacts) -> Decision {
    let mode = facts.mode.stricter(ceiling.most_trusting_mode);
    match verdict(mode, capability.permission_class()) {
        PermissionVerdict::Allow => Decision::allow(RuleId::ModeAllows),
        PermissionVerdict::Refuse => Decision::deny(RuleId::ModeRefuses),
        PermissionVerdict::Ask if facts.answered.is_some() => {
            Decision::allow(RuleId::RecordedAnswer)
        }
        PermissionVerdict::Ask if facts.owed => Decision::allow(RuleId::OwedWork),
        PermissionVerdict::Ask if facts.allowance => Decision::allow(RuleId::SessionAllowance),
        PermissionVerdict::Ask => Decision::ask(RuleId::ModeAsks),
    }
}

/// D7: an effect whose kind needs `needs` from a command of the row's
/// capability `row` is refused when issued (`Effect::issue`). A read is
/// within every row; any other group only within its own row, so a write
/// from a `read` row, or a disk write from an `edit` row, is refused.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the first 5a effect issues through Effect::issue")
)]
pub(crate) fn effect_refusal(row: Capability, needs: Capability) -> Option<RuleId> {
    (needs != Capability::Read && needs != row).then_some(RuleId::EffectExceedsCapability)
}

#[cfg(test)]
mod consent_tests;
#[cfg(test)]
mod decide_tests;
#[cfg(test)]
mod tests;
