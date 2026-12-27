//! The commands that moved into the core. A handler plans: it reads the core
//! and answers the engine commands to run, or why not. The router runs them
//! (`command/core_route.rs`). That split is proposed, not decided (ADR-0006
//! command inventory, question 14).

use serde_json::Value;
use signex_engine::Command;
use signex_i18n_ids::Translatable;

use super::DocumentState;
use crate::app::core::call_context::CallContext;
use crate::app::core::operand_value::{OperandValue, OperandValues};

mod timing_lanes;

/// What a handler wants run, as one undo step, and the command's answer.
#[derive(Debug)]
pub(crate) struct CommandPlan {
    /// None when the edit would change nothing.
    pub(crate) commands: Vec<Command>,
    pub(crate) answer: Value,
}

/// Why a handler plans nothing.
#[derive(Debug)]
pub(crate) enum PlanRefusal {
    /// English without a catalog id yet (#2644).
    Text(String),
    Named(Translatable),
}

impl From<String> for PlanRefusal {
    fn from(reason: String) -> Self {
        Self::Text(reason)
    }
}

/// Plans one command from its operands.
pub(crate) type CoreHandler =
    fn(&DocumentState, &CallContext, &OperandValues) -> Result<CommandPlan, PlanRefusal>;

/// The commands of the core, by id. `scripts/check_sheet_change_seam.sh`
/// reads the handlers' names here.
pub(crate) const CORE_COMMANDS: &[(&str, CoreHandler)] =
    &[("bind_timing_lane", DocumentState::plan_bind_timing_lane)];

/// The text operand `name`.
fn text<'a>(operands: &'a OperandValues, name: &str) -> Result<&'a str, String> {
    match operands.get(name) {
        Some(OperandValue::Text(value)) => Ok(value),
        _ => Err(format!("operand `{name}` is missing")),
    }
}
