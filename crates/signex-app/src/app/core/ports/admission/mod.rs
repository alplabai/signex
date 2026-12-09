//! Admission (ADR-0006, "Admission and confine (N12)"; ADR-0008 D3, D6, D7):
//! what the core holds about who may act, and the pure decision over a
//! request's subject. The driving adapter stamps the subject and passes it in;
//! the core never stamps one. The vocabulary is `signex_commands::admission`.
//! SS-0b part 1 decides the subject step only; the catalog, mode and consent
//! rules join it in the later parts (#3720).

use signex_commands::admission::{Membership, RuleId, ServiceCheck, ServiceHandle, Subject};

/// What admission holds for one core instance.
pub(crate) struct Admission {
    /// The membership with each member's ceiling; `None` denies every
    /// request with `no-ceiling` (D6).
    membership: Option<Membership>,
    /// Accepts only the service handle this core issued (D3).
    service: ServiceCheck,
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

    /// The subject step: `Some(rule)` denies; `None` leaves the request to
    /// the gates that follow (the agent channel's allowlist and mode, the
    /// CLI's policy). It only narrows.
    pub(crate) fn subject_refusal(&self, subject: &Subject) -> Option<RuleId> {
        let Some(membership) = &self.membership else {
            return Some(RuleId::NoCeiling);
        };
        if self.service.accepts(subject) {
            // No catalog command is a `Service` row (D7).
            return Some(RuleId::DefaultDeny);
        }
        match subject
            .actor()
            .and_then(|actor| membership.ceiling_of(actor))
        {
            None => Some(RuleId::NotAMember),
            Some(ceiling) if !ceiling.project_read => Some(RuleId::NoProjectRead),
            Some(_) => None,
        }
    }

    /// A core that never got its policy, or a restarted one before its
    /// first snapshot (D21).
    #[cfg(test)]
    pub(crate) fn forget_membership(&mut self) {
        self.membership = None;
    }
}

#[cfg(test)]
mod tests;
