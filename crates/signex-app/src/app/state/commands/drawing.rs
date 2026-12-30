//! `edit_no_erc_rules id=.. [rules=..] [document=..]` (#1699): the rules the
//! No-ERC directive `id` silences; `rules` left out or empty silences every
//! rule. A Properties checkbox plans the same edit
//! (`handlers/canvas/place_point.rs`). See `docs/SCHEMATIC_DIRECTIVES.md`.

use std::path::Path;

use serde_json::{Value, json};
use signex_engine::Command;
use signex_types::schematic::{
    ALL_ERC_RULES, NoErcDirective, canonical_no_erc_rules, parse_erc_exclusions,
};
use uuid::Uuid;

use super::edit_sheet::plan_on_edit_sheet;
use super::{
    AskedAs, CommandCall, CommandPlan, PlanRefusal, RunShown, SheetAnswer, SheetPlan, text,
};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::DocumentState;

impl DocumentState {
    pub(super) fn plan_edit_no_erc_rules(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(self, call, operands, |sheet| {
            let id = text(operands, "id")?;
            let id = Uuid::parse_str(id.trim())
                .map_err(|_| format!("`id`: `{id}` is not a directive id"))?;
            let engine =
                (self.engines.get(sheet)).ok_or_else(|| "no schematic is open".to_string())?;
            let directive = (engine.document().no_erc_directives.iter())
                .find(|d| d.uuid == id)
                .ok_or_else(|| format!("no No-ERC directive {id} is on this sheet"))?;
            let rules = match operands.get("rules") {
                Some(OperandValue::Text(listed)) => erc_rule_ids("rules", listed)?,
                _ => Vec::new(),
            };
            Ok(plan_no_erc_rules(sheet, directive, rules))
        })
    }
}

/// The edit that makes `rules` the rules `directive`, on the sheet at
/// `sheet`, silences. The answer is the directive as the engine stores it.
pub(crate) fn plan_no_erc_rules(
    sheet: &Path,
    directive: &NoErcDirective,
    rules: Vec<String>,
) -> SheetPlan {
    let id = directive.uuid;
    let stored = NoErcDirective {
        rules: canonical_no_erc_rules(rules.clone()),
        ..directive.clone()
    };
    SheetPlan {
        sheet: sheet.to_path_buf(),
        commands: vec![Command::SetNoErcRules { id, rules }],
        answer: SheetAnswer::Planned(json!({
            "id": id.to_string(),
            "kind": "no_erc",
            "directive": serde_json::to_value(stored).unwrap_or(Value::Null),
        })),
        shown: RunShown::ONE_EDIT,
        asked: AskedAs::Operands,
        notices: Vec::new(),
    }
}

/// The comma-separated ERC rule ids `listed`, the operand `name`. Each must
/// be a built-in rule's, a `user::` rule's or `*` (every rule).
pub(crate) fn erc_rule_ids(name: &str, listed: &str) -> Result<Vec<String>, String> {
    let ids = parse_erc_exclusions(listed);
    if let Some(unknown) = ids.iter().find(|id| !is_erc_rule_id(id)) {
        return Err(format!(
            "`{name}`: `{unknown}` is not an ERC rule id; give ids such as \
             builtin::unused_pin, user::<name> or * for every rule"
        ));
    }
    Ok(ids)
}

fn is_erc_rule_id(id: &str) -> bool {
    id == ALL_ERC_RULES
        || id
            .strip_prefix("user::")
            .is_some_and(|name| !name.is_empty())
        || signex_erc::RuleKind::ALL
            .iter()
            .any(|kind| signex_erc::RuleId::builtin(*kind).as_str() == id)
}
