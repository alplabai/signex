//! Admission (ADR-0006, "Admission and confine (N12)"; ADR-0008 D3, D6, D7,
//! D8, D13): what the core holds about who may act, and the one pure decision
//! over a request's subject, its action and, for an agent on a channel that
//! can ask, its mode. Deny overrides, and the default is deny. The driving
//! adapter stamps the subject and passes it in; the core never stamps one.
//! The vocabulary is `signex_commands::admission`. What is journaled is
//! [`is_journaled`]; the golden table (`testdata/admission.golden.tsv`) and
//! the monotonicity test pin the decision over its closed fact space.

mod admitted;
mod bind_completion;
mod bound_roots;
mod clear_outputs;
mod command_folder;
mod consent;
mod delete;
mod history_view;
mod journal_grant;
mod journal_read_grant;
mod library_grants;
mod loose_roots;
mod personal_record;
mod picked_file;
mod recovery_copy;
mod repository_write;
mod root_grants;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the core's run of a command takes the right next (#2326)"
    )
)]
mod run_right;
mod stamp;
mod standalone_read;
mod tickets;
mod version_grant;

use signex_commands::admission::{
    Ceiling, ConfineRule, Decision, Membership, RuleId, ServiceCheck, ServiceHandle, ServiceRow,
    Subject, is_session_wide,
};
use signex_commands::capability::{Capability, capability_of};
use signex_commands::catalog::CommandMetadata;
use signex_commands::permission::{AgentPermissionMode, PermissionVerdict, verdict};
use signex_io::OriginClass;

pub use admitted::Admitted;
pub(crate) use admitted::{EffectTarget, Purpose};
pub(crate) use bind_completion::{BindCompletion, BindHolder};
pub(crate) use bound_roots::BoundRoots;
pub(crate) use clear_outputs::ClearGrant;
pub(crate) use consent::{ConsentProof, ConsentRequest, FootprintRevision};
#[cfg(any(test, feature = "__internal_tests"))]
pub(crate) use recovery_copy::recovery_stamp_for_tests;
pub(crate) use root_grants::{BindRecorded, OwedRelease};
pub(crate) use stamp::NotAdmitted;
pub(crate) use tickets::ConsentTickets;

/// What admission holds for one core instance.
pub(crate) struct Admission {
    /// The membership with each member's ceiling; `None` denies every
    /// request with `no-ceiling` (D6), except this core's own `Service` row
    /// "apply a policy snapshot" (D21, #3811).
    membership: Option<Membership>,
    /// Accepts only the service handle this core issued (D3).
    service: ServiceCheck,
    /// Where each subject's reads may reach (N12): configurator input, only
    /// ever narrowed after construction.
    confine: ConfineRule,
    /// The store roots bound so far, which scopes are stamped over.
    roots: BoundRoots,
    /// Marks the rights to run a command that this admission gave.
    issuer: run_right::IssuerMark,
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
    /// One of the `Service` rows (D7).
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "the policy and timer adapters call it from SS-6 and SS-7"
        )
    )]
    Service(ServiceRow),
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
/// let in before (#3684), and if so whether its change is made (#3731).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ModeFacts {
    pub(crate) mode: AgentPermissionMode,
    pub(crate) allowance: bool,
    pub(crate) answered: Option<ConsentProof>,
    pub(crate) owed: Option<OwedMark>,
}

/// Owed work met again (D9), told apart by whether its change is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OwedMark {
    /// Its change is still to be made: a mode that now asks lets it run, as
    /// the mode let it in before (#3684).
    NotStarted,
    /// Its change is made and what it owes is not (a sketch move's solve): a
    /// mode that now asks denies it, and the caller takes it back, until
    /// park-and-ask lands (#3731).
    Applied,
}

impl Admission {
    /// The configurator's construction, with the core's one service handle
    /// for its policy and timer adapters.
    pub(crate) fn new(membership: Membership, confine: ConfineRule) -> (Self, ServiceHandle) {
        let service = ServiceCheck::default();
        let handle = service.handle();
        let admission = Self {
            membership: Some(membership),
            service,
            confine,
            roots: BoundRoots::default(),
            issuer: run_right::IssuerMark::default(),
        };
        (admission, handle)
    }

    /// [`Self::new`] with the desktop's confine rule: a person reaches the
    /// whole store. Only the desktop configurator (`bootstrap/new.rs`) and
    /// tests build it (the ast-grep rule `confine-rule-desktop-only`).
    pub(crate) fn desktop(membership: Membership) -> (Self, ServiceHandle) {
        Self::new(membership, ConfineRule::desktop())
    }

    /// The confine rule (N12).
    pub(crate) fn confine(&self) -> &ConfineRule {
        &self.confine
    }

    /// Narrow the confine rule to `to` ([`ConfineRule::narrow_to`]): the one
    /// change it takes after construction.
    pub(crate) fn narrow_confine(&mut self, to: &ConfineRule) {
        self.confine.narrow_to(to);
    }

    /// The subject step alone (D6, D7): `Err(rule)` denies. The `answer`
    /// call is admitted by it like any call before its answer is recorded;
    /// it is no `Service` row, so the core's own service is denied it.
    pub(crate) fn subject_step(&self, subject: &Subject) -> Result<(), RuleId> {
        match self.subject_ceiling(subject)? {
            Some(_) => Ok(()),
            None => Err(RuleId::DefaultDeny),
        }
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
            // With no ceiling the core's own service may still apply its
            // first policy snapshot; nothing else passes (D21, #3811).
            Err(RuleId::NoCeiling)
                if matches!(action, Action::Service(ServiceRow::ApplyPolicySnapshot))
                    && self.service.accepts(subject) =>
            {
                return Decision::allow(RuleId::ServiceRow);
            }
            Err(rule) => return Decision::deny(rule),
            // The core's own service may do exactly its rows, and no catalog
            // command (D3, D7).
            Ok(None) if matches!(action, Action::Service(_)) => {
                return Decision::allow(RuleId::ServiceRow);
            }
            Ok(None) => return Decision::deny(RuleId::DefaultDeny),
            Ok(Some(ceiling)) => ceiling,
        };
        let capability = match *action {
            // A `Service` row is no member's.
            Action::Service(_) => return Decision::deny(RuleId::DefaultDeny),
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

    /// The subject step: the acting user's ceiling, `None` for the core's
    /// own service (no member, D3), or the rule that denies. No ceiling
    /// denies every subject, the service too; `decide` lets the service's
    /// "apply a policy snapshot" row through first (D21, #3811).
    fn subject_ceiling(&self, subject: &Subject) -> Result<Option<&Ceiling>, RuleId> {
        let Some(membership) = &self.membership else {
            return Err(RuleId::NoCeiling);
        };
        if self.service.accepts(subject) {
            return Ok(None);
        }
        match subject
            .actor()
            .and_then(|actor| membership.ceiling_of(actor))
        {
            None => Err(RuleId::NotAMember),
            Some(ceiling) if !ceiling.project_read => Err(RuleId::NoProjectRead),
            Some(ceiling) => Ok(Some(ceiling)),
        }
    }

    /// The subject step alone: `Some(rule)` denies.
    #[cfg(test)]
    pub(crate) fn subject_refusal(&self, subject: &Subject) -> Option<RuleId> {
        self.subject_step(subject).err()
    }

    /// The bound roots `old` recorded, kept by this admission: a test's
    /// policy change mid-session, which replaces the admission but not the
    /// binds the store holds.
    #[cfg(test)]
    pub(crate) fn keep_binds_of(&mut self, old: Self) {
        self.roots = old.roots;
    }

    /// A core that never got its policy, or a restarted one before its
    /// first snapshot (D21).
    #[cfg(test)]
    pub(crate) fn forget_membership(&mut self) {
        self.membership = None;
    }
}

/// D7: a decision is journaled when it is not Allow, or when its subject is
/// not a person. A person's Allow is not: its rule goes on the undo step
/// and into provenance, so the desktop writes nothing per drag tick.
pub(crate) fn is_journaled(subject: &Subject, decision: &Decision) -> bool {
    decision.verdict != PermissionVerdict::Allow || subject.origin() != OriginClass::Person
}

/// D8: the mode, clamped to the ceiling's most trusting mode, decides for
/// the capability's permission class. Owed work whose change is made, with
/// no grant rule of D7 to let it in, is denied where the mode asks (#3731).
fn mode_decision(ceiling: &Ceiling, capability: Capability, facts: &ModeFacts) -> Decision {
    let mode = facts.mode.stricter(ceiling.most_trusting_mode);
    match verdict(mode, capability.permission_class()) {
        PermissionVerdict::Allow => Decision::allow(RuleId::ModeAllows),
        PermissionVerdict::Refuse => Decision::deny(RuleId::ModeRefuses),
        PermissionVerdict::Ask if facts.answered.is_some() => {
            Decision::allow(RuleId::RecordedAnswer)
        }
        PermissionVerdict::Ask if facts.owed == Some(OwedMark::NotStarted) => {
            Decision::allow(RuleId::OwedWork)
        }
        PermissionVerdict::Ask if facts.allowance => Decision::allow(RuleId::SessionAllowance),
        PermissionVerdict::Ask if facts.owed == Some(OwedMark::Applied) => {
            Decision::deny(RuleId::OwedWork)
        }
        PermissionVerdict::Ask => Decision::ask(RuleId::ModeAsks),
    }
}

/// D7: an effect whose kind needs `needs` from a command of the row's
/// capability `row` is refused when issued (`Effect::issue`). A read is
/// within every row; any other group only within its own row, so a write
/// from a `read` row, or a disk write from an `edit` row, is refused.
pub(crate) fn effect_refusal(row: Capability, needs: Capability) -> Option<RuleId> {
    (needs != Capability::Read && needs != row).then_some(RuleId::EffectExceedsCapability)
}

#[cfg(test)]
mod clear_outputs_tests;
#[cfg(test)]
mod command_folder_tests;
#[cfg(test)]
mod consent_tests;
#[cfg(test)]
mod decide_tests;
// `pub(crate)`: `app/effect_clock_tests.rs` runs the checks that need a time.
#[cfg(test)]
pub(crate) mod delete_tests;
#[cfg(test)]
mod fact_space_tests;
#[cfg(test)]
mod golden_tests;
// `pub(crate)`: `app/effect_clock_tests.rs` runs the checks that need a time.
#[cfg(test)]
pub(crate) mod history_view_tests;
#[cfg(test)]
mod holder_tests;
#[cfg(test)]
mod journal_grant_tests;
// `pub(crate)`: `app/effect_clock_tests.rs` runs the checks that need a time.
#[cfg(test)]
pub(crate) mod journal_read_grant_tests;
// `pub(crate)`: `app/effect_clock_tests.rs` runs the checks that need a time.
#[cfg(test)]
pub(crate) mod library_grant_tests;
#[cfg(test)]
mod monotonicity_tests;
// `pub(crate)`: `app/effect_clock_tests.rs` runs the checks that need a time.
#[cfg(test)]
pub(crate) mod personal_record_tests;
#[cfg(test)]
mod picked_file_tests;
// `pub(crate)`: `app/effect_clock_tests.rs` runs the checks that need a time.
#[cfg(test)]
pub(crate) mod recovery_copy_tests;
#[cfg(test)]
mod refusal_table_tests;
// `pub(crate)`: `app/effect_clock_tests.rs` runs the checks that need a time.
#[cfg(test)]
pub(crate) mod repository_write_tests;
#[cfg(test)]
mod run_right_tests;
#[cfg(test)]
mod stamp_tests;
#[cfg(test)]
mod tests;
// `pub(crate)`: `app/effect_clock_tests.rs` runs the checks that need a time.
#[cfg(test)]
pub(crate) mod version_grant_tests;
