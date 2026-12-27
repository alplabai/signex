//! One verdict per requirement of a requirement check run (#3066): pass,
//! fail or not checked, with the waiver that accepts a failure and the
//! evidence of each finding. ERC and DRC reports leave the list out. Shape:
//! `docs/CLI.md`, "Requirement checks".

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// How a requirement came out of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum VerdictStatus {
    /// Evaluated and met.
    Pass,
    /// Evaluated and not met: at least one measured shortfall.
    Fail,
    /// Not evaluated: turned off, unreadable, an id missing or repeated, or
    /// a fact the check needs is missing (no board, a run that did not
    /// finish, a part with no state, an unpriced line).
    NotChecked,
}

/// The verdict on one entry of the requirements list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RequirementVerdict {
    /// The rule the entry's findings are filed under (`req::<id>`).
    pub rule: String,
    /// The entry's place in the list, from 0.
    pub index: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    pub status: VerdictStatus,
    /// Why a requirement was not checked, when nothing else says it (turned
    /// off, unreadable, its id).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The waiver that moved this failure's findings to `waived`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiver: Option<Value>,
    /// One object per finding of the entry, waived or not: its `message`,
    /// `sheet` and `evidence`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<Value>,
}

impl RequirementVerdict {
    /// A failure a waiver accepts.
    pub fn is_waived(&self) -> bool {
        self.status == VerdictStatus::Fail && self.waiver.is_some()
    }
}
