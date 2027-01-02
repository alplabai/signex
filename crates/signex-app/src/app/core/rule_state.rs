//! One step of a project's rule history: plain data, UI-free (ADR-0006).

use signex_types::project::{ProjectData, ProjectRules, UnreadSetting, UnreadValue};

/// What one rule-history step restores: the project's stored rule set and
/// its router tool diameter, which a fab tier or profile preset sets in
/// the same step as its rules.
#[derive(Debug, Clone, PartialEq)]
pub struct RuleState {
    pub rules: Option<ProjectRules>,
    pub router_tool_diameter: Option<f64>,
    /// A stored diameter this build could not read (#4210): kept until a
    /// diameter is set, and put back by the undo of that step.
    pub router_tool_unread: Option<UnreadValue>,
}

impl RuleState {
    /// The rule state `data` holds now.
    pub fn of(data: &ProjectData) -> Self {
        Self {
            rules: data.rules.clone(),
            router_tool_diameter: data.router_tool_diameter(),
            router_tool_unread: Self::router_tool_unread_of(data),
        }
    }

    /// The unread stored router tool diameter of `data`, when it has one.
    pub fn router_tool_unread_of(data: &ProjectData) -> Option<UnreadValue> {
        data.unread(UnreadSetting::RouterToolDiameter).cloned()
    }
}

/// Test-only: production records a full [`RuleState`]; a rule set alone
/// would make its undo clear the project's router tool.
#[cfg(test)]
impl From<Option<ProjectRules>> for RuleState {
    /// A rule set alone, with no router tool.
    fn from(rules: Option<ProjectRules>) -> Self {
        Self {
            rules,
            router_tool_diameter: None,
            router_tool_unread: None,
        }
    }
}
