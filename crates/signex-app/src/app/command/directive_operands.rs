//! The ERC rule operand of `place_no_erc`. The directive commands are in the
//! core (`state/commands/directives.rs`).

use super::{CommandArgs, OperandValue};
use crate::app::state::commands::drawing::erc_rule_ids;

/// Operand `name` as comma-separated ERC rule ids, `None` when absent.
pub(super) fn rule_ids(args: &CommandArgs, name: &str) -> Result<Option<Vec<String>>, String> {
    match args.operand(name) {
        Some(OperandValue::Text(listed)) => erc_rule_ids(name, listed).map(Some),
        _ => Ok(None),
    }
}
