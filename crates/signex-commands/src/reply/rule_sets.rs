//! The answer of `rules_set_unapply` (#4329): the constraint set as it is
//! after the use was removed. The other `rules_set_*` commands answer the
//! same set row, built by the same code, without a schema yet.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;

/// A constraint set after a use was removed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct RuleSetReply {
    pub set: RuleSetRow,
}

/// One constraint set: its limits, severity and where it is applied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct RuleSetRow {
    pub name: String,
    /// Each limit id (`min_clearance`) with its length as written (`0.8mm`).
    pub limits: BTreeMap<String, String>,
    /// `error`, `warning` or `info`.
    pub severity: String,
    /// Where the set is applied, in the order applied.
    pub uses: Vec<RuleSetUseRow>,
}

/// One use of a set: a scope and the rules the set wrote for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct RuleSetUseRow {
    /// The scope as a scope cell writes it (`class == "HV"`).
    pub scope: String,
    pub rules: Vec<String>,
}
