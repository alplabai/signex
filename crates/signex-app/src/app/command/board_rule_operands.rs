//! `set_pour_properties`, a pour's fill priority and island removal, for an
//! agent or the CLI. It acts on the board `document` names, is one undo step
//! and answers with what the board then holds. It runs the zone edits the
//! pour's Properties rows run. The teardrop settings plan in the core
//! (`state/commands/board_rules.rs`).
//! Behaviour: `docs/PCB_TOOLS.md`, "Teardrop rule" and "Pour properties".

use serde_json::{Value, json};
use signex_engine::pcb::primitive_edit::{ZoneEdit, zone_edits_command};
use signex_i18n::{ids, t};
use uuid::Uuid;

use super::board_edit_operands::{answered, board, named_board, refused, text, uuids};
use super::{CommandArgs, OperandValue};
use crate::app::Signex;

use super::Ran;

fn flag(args: &CommandArgs, name: &str) -> Option<bool> {
    match args.operand(name) {
        Some(OperandValue::Bool(on)) => Some(*on),
        _ => None,
    }
}

/// The plain number operand `name`, `Ok(None)` when not given. A comma is
/// refused with its own reason (#2182).
fn number(args: &CommandArgs, name: &str) -> Result<Option<f64>, String> {
    let Some(raw) = text(args, name) else {
        return Ok(None);
    };
    if let Some(refused) = super::OperandError::comma_decimal(name, raw) {
        return Err(refused.render_en_us());
    }
    raw.trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .map(Some)
        .ok_or_else(|| format!("`{name}` must be a number, not `{raw}`"))
}

/// The pour edits the operands ask for, in Properties' row order.
fn pour_edits(args: &CommandArgs) -> Result<Vec<ZoneEdit>, String> {
    let mut edits = Vec::new();
    if let Some(priority) = number(args, "priority")? {
        edits.push(ZoneEdit::Priority(priority));
    }
    if let Some(area) = number(args, "islands_below")? {
        edits.push(ZoneEdit::MinIslandArea(area));
    }
    if let Some(width) = number(args, "neck_width")? {
        edits.push(ZoneEdit::NeckWidth(width));
    }
    if let Some(on) = flag(args, "dead_copper") {
        edits.push(ZoneEdit::RemoveDeadIslands(on));
    }
    // #4380: `edge_clearance=rule` clears the pour's own value.
    if text(args, "edge_clearance").map(str::trim) == Some("rule") {
        edits.push(ZoneEdit::EdgeClearance(None));
    } else if let Some(mm) = number(args, "edge_clearance")
        .map_err(|why| format!("{why}, or `rule` to follow the board's edge rule"))?
    {
        edits.push(ZoneEdit::EdgeClearance(Some(mm)));
    }
    if edits.is_empty() {
        return Err("`set_pour_properties` needs at least one of `priority`, \
                    `islands_below`, `neck_width`, `dead_copper` and `edge_clearance`"
            .to_string());
    }
    Ok(edits)
}

/// `set_pour_properties document=.. ids=.. [priority=..] [islands_below=..]
/// [neck_width=..] [dead_copper=..] [edge_clearance=<mm>|rule]`: polygon
/// pours only, as their Properties rows.
pub(super) fn set_pour_properties(app: &mut Signex, args: &CommandArgs) -> Ran {
    let path = match named_board(app, args, "`set_pour_properties`") {
        Ok(path) => path,
        Err(reason) => return refused(reason),
    };
    let targets = match uuids(args) {
        Ok(targets) => targets,
        Err(reason) => return refused(reason),
    };
    let edits = match pour_edits(args) {
        Ok(edits) => edits,
        Err(reason) => return refused(reason),
    };
    let Some(held) = board(app, &path) else {
        return refused("the board is no longer open");
    };
    let is_pour = |id: &Uuid| held.zones.iter().any(|z| z.uuid == *id && z.is_pour());
    if let Some(id) = targets.iter().find(|id| !is_pour(id)) {
        return refused(format!("{id} is not a polygon pour of the board"));
    }
    let command = match zone_edits_command(held, &targets, &edits) {
        Ok(command) => command,
        Err(why) => return refused(why.to_string()),
    };
    if let Some(command) = command {
        let label = t!(app.ui_state.i18n, ids::PCB_PRIM_POUR_TITLE).into_string();
        if let Err(why) = app.run_board_step(&path, vec![command], &label) {
            return refused(why);
        }
    }
    let pours: Vec<Value> = board(app, &path)
        .map(|b| {
            b.zones
                .iter()
                .filter(|z| targets.contains(&z.uuid))
                .map(|z| {
                    json!({
                        "id": z.uuid,
                        "priority": z.priority,
                        "islands_below_mm2": z.min_island_area,
                        "neck_width_mm": z.neck_width,
                        "dead_copper": z.remove_dead_islands,
                        "edge_clearance_mm": z.pour_edge_clearance_mm(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    answered(json!({ "document": path, "pours": pours }))
}

#[cfg(test)]
#[path = "board_rule_operand_tests.rs"]
mod tests;
