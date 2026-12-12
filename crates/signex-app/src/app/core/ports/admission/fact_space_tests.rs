//! The closed fact space of admission's decision in SS-0b (ADR-0008 D7):
//! every value of every fact `Admission::decide` reads, for the golden table
//! and the monotonicity test. The subject, the policy (no ceiling, a member,
//! not a member), the ceiling (project read, whether it holds the row's
//! group, the session-wide flag, the most trusting mode), the row (none,
//! unclassified, a capability or a `Service` row, and whether it is
//! session-wide) and, for an agent, its mode facts. The goal-grant facts
//! join in SS-1, and the footprint's leases in SS-7.

use std::collections::BTreeSet;

use signex_commands::admission::{Ceiling, Decision, Membership, ServiceRow, Subject};
use signex_commands::capability::Capability;
use signex_commands::permission::{AgentPermissionMode as Mode, PermissionVerdict};
use signex_io::ActorId;

use super::{Action, Admission, ConsentProof, ModeFacts, OwedMark};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Who {
    Person,
    Agent,
    /// The core's own service, through the handle it issued.
    Service,
    /// A handle another core issued.
    OtherService,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Policy {
    /// No ceiling and membership were handed in.
    None,
    /// The acting user `a` is the member.
    Member,
    /// The one member is someone else.
    NotMember,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Row {
    /// The command has no catalog row.
    Missing,
    Unclassified,
    Capability(Capability),
    Service(ServiceRow),
}

/// An agent's mode facts (D8, D7): its mode, and whether it holds a session
/// allowance, a recorded answer, or is owed work the mode let in before,
/// its change still to be made or made (#3731).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ModeFact {
    pub(super) mode: Mode,
    pub(super) allowance: bool,
    pub(super) answered: bool,
    pub(super) owed: Option<OwedMark>,
}

/// Each value the owed mark takes.
pub(super) const OWED: [Option<OwedMark>; 3] =
    [None, Some(OwedMark::NotStarted), Some(OwedMark::Applied)];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Point {
    pub(super) who: Who,
    pub(super) policy: Policy,
    pub(super) project_read: bool,
    pub(super) row: Row,
    /// The row is session-wide (D13).
    pub(super) session_wide: bool,
    /// The ceiling holds the row's capability group.
    pub(super) holds: bool,
    /// The ceiling's session-wide flag.
    pub(super) flag: bool,
    pub(super) trusting: Mode,
    /// `None` where no mode applies: the person, `Service`, and an agent on
    /// a transport that narrowed it itself or passed its mode at its gate.
    pub(super) mode: Option<ModeFact>,
}

fn member(name: &str) -> ActorId {
    ActorId::opaque(name).expect("an opaque id")
}

impl Point {
    /// What admission decides at this point.
    pub(super) fn decide(&self) -> Decision {
        let ceiling = Ceiling {
            project_read: self.project_read,
            capabilities: self.capabilities(),
            most_trusting_mode: self.trusting,
            session_wide: self.flag,
        };
        let holder = member(if self.policy == Policy::NotMember {
            "b"
        } else {
            "a"
        });
        let membership = Membership::new([(holder, ceiling)]).expect("one member");
        let (mut admission, own) = Admission::new(
            membership,
            signex_commands::admission::ConfineRule::desktop(),
        );
        if self.policy == Policy::None {
            admission.forget_membership();
        }
        let subject = match self.who {
            Who::Person => Subject::person(member("a")),
            Who::Agent => Subject::agent(member("a")),
            Who::Service => Subject::service(&own),
            Who::OtherService => {
                let (_other, foreign) = Admission::new(
                    Membership::new([]).expect("none"),
                    signex_commands::admission::ConfineRule::desktop(),
                );
                Subject::service(&foreign)
            }
        };
        let session_wide = self.session_wide;
        let action = match self.row {
            Row::Missing => Action::NoRow,
            Row::Unclassified => Action::Row {
                capability: None,
                session_wide,
            },
            Row::Capability(capability) => Action::Row {
                capability: Some(capability),
                session_wide,
            },
            Row::Service(row) => Action::Service(row),
        };
        let facts = self.mode.map(|fact| ModeFacts {
            mode: fact.mode,
            allowance: fact.allowance,
            answered: fact.answered.then(|| ConsentProof::for_tests(1)),
            owed: fact.owed,
        });
        admission.decide(&subject, &action, facts.as_ref())
    }

    /// Every group, or every group but the row's (none for a row without
    /// one).
    fn capabilities(&self) -> BTreeSet<Capability> {
        match (self.row, self.holds) {
            (_, true) => Capability::ALL.into(),
            (Row::Capability(row), false) => {
                Capability::ALL.into_iter().filter(|c| *c != row).collect()
            }
            (_, false) => BTreeSet::new(),
        }
    }

    /// The point as the golden table's fact columns spell it.
    pub(super) fn cells(&self) -> [String; 12] {
        let yes = |on: bool| if on { "yes" } else { "no" }.to_string();
        let who = match self.who {
            Who::Person => "person",
            Who::Agent => "agent",
            Who::Service => "service",
            Who::OtherService => "other-service",
        };
        let policy = match self.policy {
            Policy::None => "none",
            Policy::Member => "member",
            Policy::NotMember => "not-member",
        };
        let row = match self.row {
            Row::Missing => "no-row".to_string(),
            Row::Unclassified => "unclassified".to_string(),
            Row::Capability(capability) => capability.name().to_string(),
            Row::Service(row) => format!("service:{}", row.name()),
        };
        let fact =
            |pick: fn(&ModeFact) -> bool| self.mode.as_ref().map_or("-".into(), |m| yes(pick(m)));
        let owed = self.mode.map_or("-", |m| match m.owed {
            None => "no",
            Some(OwedMark::NotStarted) => "not-started",
            Some(OwedMark::Applied) => "applied",
        });
        [
            who.to_string(),
            policy.to_string(),
            yes(self.project_read),
            row,
            yes(self.session_wide),
            yes(self.holds),
            yes(self.flag),
            self.trusting.name().to_string(),
            self.mode.map_or("-".into(), |m| m.mode.name().to_string()),
            fact(|m| m.allowance),
            fact(|m| m.answered),
            owed.to_string(),
        ]
    }
}

/// Deny < Ask < Allow.
pub(super) fn rank(decision: Decision) -> u8 {
    match decision.verdict {
        PermissionVerdict::Refuse => 0,
        PermissionVerdict::Ask => 1,
        PermissionVerdict::Allow => 2,
    }
}

/// Each row with the session-wide values it can take: only a catalog row is
/// ever session-wide.
fn rows() -> Vec<(Row, bool)> {
    let mut rows = vec![(Row::Missing, false)];
    for session_wide in [false, true] {
        rows.push((Row::Unclassified, session_wide));
        rows.extend(Capability::ALL.map(|c| (Row::Capability(c), session_wide)));
    }
    rows.extend(ServiceRow::ALL.map(|row| (Row::Service(row), false)));
    rows
}

/// The mode facts `who` can come with: only an agent meets a mode.
pub(super) fn modes(who: Who) -> Vec<Option<ModeFact>> {
    let mut modes = vec![None];
    if who != Who::Agent {
        return modes;
    }
    for mode in Mode::ALL {
        for bits in 0..4_u8 {
            for owed in OWED {
                modes.push(Some(ModeFact {
                    mode,
                    allowance: bits & 1 != 0,
                    answered: bits & 2 != 0,
                    owed,
                }));
            }
        }
    }
    modes
}

/// Every point of the space.
pub(super) fn space() -> Vec<Point> {
    let mut points = Vec::new();
    let whos = [Who::Person, Who::Agent, Who::Service, Who::OtherService];
    let policies = [Policy::None, Policy::Member, Policy::NotMember];
    for who in whos {
        for policy in policies {
            for (row, session_wide) in rows() {
                for bits in 0..8_u8 {
                    for trusting in Mode::ALL {
                        for mode in modes(who) {
                            points.push(Point {
                                who,
                                policy,
                                project_read: bits & 1 != 0,
                                row,
                                session_wide,
                                holds: bits & 2 != 0,
                                flag: bits & 4 != 0,
                                trusting,
                                mode,
                            });
                        }
                    }
                }
            }
        }
    }
    points
}
