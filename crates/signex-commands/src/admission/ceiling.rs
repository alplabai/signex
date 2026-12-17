//! What the shell's policy source hands in (ADR-0008 D6): the membership and
//! each member's ceiling, as flat data. No role, plan or account type
//! (ADR-0007 D1).

use std::collections::BTreeSet;
use std::fmt;

use signex_io::ActorId;

use super::RuleId;
use crate::capability::Capability;
use crate::permission::AgentPermissionMode;

/// The most a member may do. An agent's ceiling is its acting user's (D8).
/// The writable `StoreKey` prefixes join with the footprint rule that reads
/// them (#3720).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ceiling {
    pub project_read: bool,
    /// The capability groups the member's commands may need.
    pub capabilities: BTreeSet<Capability>,
    /// The most trusting agent mode the member's agents may run in.
    pub most_trusting_mode: AgentPermissionMode,
    /// May run session-wide commands (D13).
    pub session_wide: bool,
}

/// The members of a session, each with a ceiling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Membership {
    members: Vec<(ActorId, Ceiling)>,
}

/// Why a policy source's membership is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MembershipError {
    /// The default id enters only through [`unrestricted`] (D4).
    NamesTheDefaultId,
    /// More than one member before the gate opens (D19).
    MultiMemberNotReady,
}

impl fmt::Display for MembershipError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NamesTheDefaultId => {
                f.write_str("a membership a policy source names may not hold the default id")
            }
            Self::MultiMemberNotReady => write!(
                f,
                "a membership of more than one member is refused until the multi-member gate opens ({})",
                RuleId::MultiMemberNotReady
            ),
        }
    }
}

impl std::error::Error for MembershipError {}

impl Membership {
    pub fn new(
        members: impl IntoIterator<Item = (ActorId, Ceiling)>,
    ) -> Result<Self, MembershipError> {
        let members: Vec<_> = members.into_iter().collect();
        if members.iter().any(|(actor, _)| actor.is_default()) {
            return Err(MembershipError::NamesTheDefaultId);
        }
        // The PR that opens the gate (D19) removes this refusal and its test.
        if members.len() > 1 {
            return Err(MembershipError::MultiMemberNotReady);
        }
        Ok(Self { members })
    }

    pub fn members(&self) -> impl Iterator<Item = &ActorId> {
        self.members.iter().map(|(actor, _)| actor)
    }

    pub fn ceiling_of(&self, actor: &ActorId) -> Option<&Ceiling> {
        self.members
            .iter()
            .find(|(member, _)| member == actor)
            .map(|(_, ceiling)| ceiling)
    }
}

/// The desktop, the CLI and the test boot (D6, D17): the membership
/// `{default id}` with a ceiling of project read, every capability group,
/// `full-auto` and the session-wide flag; and that id, the one person the
/// configurator's own transports act for. Only the files listed in
/// `scripts/unrestricted-users.txt` call it.
pub fn unrestricted() -> (Membership, ActorId) {
    let person = ActorId::default_local();
    let ceiling = Ceiling {
        project_read: true,
        capabilities: Capability::ALL.into(),
        most_trusting_mode: AgentPermissionMode::FullAuto,
        session_wide: true,
    };
    let membership = Membership {
        members: vec![(person.clone(), ceiling)],
    };
    (membership, person)
}
