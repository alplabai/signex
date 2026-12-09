//! The ids admission decides by (ADR-0008 D7): every outcome names the rule
//! that gave it. Locale-neutral, so a reply, a journal line and a test can
//! name one.

use std::fmt;

/// A rule of admission. The ADR's own ids keep its spelling; a rule the ADR
/// names without an id gets one here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RuleId {
    /// No ceiling and membership were handed in: deny everything (D6).
    NoCeiling,
    /// A membership of more than one member before the gate opens (D19).
    MultiMemberNotReady,
    /// The acting user is not a member (D3, D7).
    NotAMember,
    /// The acting user's ceiling holds no project read (D7).
    NoProjectRead,
    /// No rule allows the request: the default is deny (D7).
    DefaultDeny,
}

impl RuleId {
    pub const ALL: [Self; 5] = [
        Self::NoCeiling,
        Self::MultiMemberNotReady,
        Self::NotAMember,
        Self::NoProjectRead,
        Self::DefaultDeny,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::NoCeiling => "no-ceiling",
            Self::MultiMemberNotReady => "multi-member-not-ready",
            Self::NotAMember => "not-a-member",
            Self::NoProjectRead => "no-project-read",
            Self::DefaultDeny => "default-deny",
        }
    }
}

impl fmt::Display for RuleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
