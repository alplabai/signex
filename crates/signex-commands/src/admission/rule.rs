//! The ids admission decides by (ADR-0008 D7): every outcome names the rule
//! that gave it. Locale-neutral, so a reply, a journal line and a test can
//! name one.

use std::fmt;

/// A rule of admission. The ADR's own ids keep its spelling; a rule the ADR
/// names without an id gets one here (listed in `docs/AGENT_SOCKET.md`,
/// "Admission").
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
    /// The command has no catalog row (D7).
    NoCatalogRow,
    /// The command's row has no capability (D7).
    UnclassifiedRow,
    /// The acting user's ceiling does not hold the row's capability group.
    OutsideCeiling,
    /// A session-wide command without the ceiling's session-wide flag (D13).
    SessionWide,
    /// An effect whose kind needs more than its row's capability (D7).
    EffectExceedsCapability,
    /// The agent's mode refuses the request's permission class (D8).
    ModeRefuses,
    /// The agent's mode asks the person first (D8).
    ModeAsks,
    /// The agent's mode allows the request's permission class (D8).
    ModeAllows,
    /// A session allowance of the same connection and class (D7).
    SessionAllowance,
    /// Owed work let in before, whose mode now asks: the person's answer or
    /// the mode then let it in, so it runs (#3684, D9).
    OwedWork,
    /// The ceiling holds the row's capability group, and no mode applies:
    /// the person, or a transport that narrowed the request itself (D7).
    CeilingHolds,
}

impl RuleId {
    pub const ALL: [Self; 16] = [
        Self::NoCeiling,
        Self::MultiMemberNotReady,
        Self::NotAMember,
        Self::NoProjectRead,
        Self::DefaultDeny,
        Self::NoCatalogRow,
        Self::UnclassifiedRow,
        Self::OutsideCeiling,
        Self::SessionWide,
        Self::EffectExceedsCapability,
        Self::ModeRefuses,
        Self::ModeAsks,
        Self::ModeAllows,
        Self::SessionAllowance,
        Self::OwedWork,
        Self::CeilingHolds,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::NoCeiling => "no-ceiling",
            Self::MultiMemberNotReady => "multi-member-not-ready",
            Self::NotAMember => "not-a-member",
            Self::NoProjectRead => "no-project-read",
            Self::DefaultDeny => "default-deny",
            Self::NoCatalogRow => "no-catalog-row",
            Self::UnclassifiedRow => "unclassified-row",
            Self::OutsideCeiling => "outside-ceiling",
            Self::SessionWide => "session-wide",
            Self::EffectExceedsCapability => "effect-exceeds-capability",
            Self::ModeRefuses => "mode-refuses",
            Self::ModeAsks => "mode-asks",
            Self::ModeAllows => "mode-allows",
            Self::SessionAllowance => "session-allowance",
            Self::OwedWork => "owed-work",
            Self::CeilingHolds => "ceiling-holds",
        }
    }
}

impl fmt::Display for RuleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
