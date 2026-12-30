//! `place_sheet_entry sheet=.. at=x,y name=.. [direction=..] [document=..]`
//! (#2199): one entry on the border of a sheet symbol the sheet carries. The
//! Sheet Entry tool makes its entry with the same `new_sheet_entry`. Rules:
//! `docs/CLI.md`, "Placing parts and hierarchy".

use serde_json::json;
use signex_engine::Command;
use signex_types::object_id::IdSource;
use signex_types::schematic::{ChildSheet, Point, SchematicSheet, SheetPin, normalize_port_name};

use super::edit_sheet::plan_on_edit_sheet;
use super::{
    AskedAs, CommandCall, CommandPlan, PlanRefusal, RunShown, SheetAnswer, SheetPlan, text,
};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::DocumentState;

impl DocumentState {
    pub(super) fn plan_place_sheet_entry(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(self, call, operands, |path| {
            refuse_pin_ref(operands, "at")?;
            let at = self.grid_point(call, path, operands, "at")?;
            let sheet_name = text(operands, "sheet")?;
            let name = text(operands, "name")?;
            let direction = text(operands, "direction").ok();
            let engine =
                (self.engines.get(path)).ok_or_else(|| "no schematic is open".to_string())?;
            let symbol = sheet_symbol_named(engine.document(), sheet_name)?;
            let pin = checked_entry(symbol, at, name, direction, &mut &call.ids)?;
            let answer = json!({
                "sheet": sheet_name,
                "name": pin.name,
                "direction": pin.direction,
                "at": [pin.position.x, pin.position.y],
            });
            let command = Command::PlaceSheetPin {
                sheet_id: symbol.uuid,
                pin,
            };
            self.refuse_contacts(path, std::slice::from_ref(&command), "sheet entry")?;
            Ok(SheetPlan {
                sheet: path.to_path_buf(),
                commands: vec![command],
                answer: SheetAnswer::Planned(answer),
                shown: RunShown::COMMAND_OVERLAY_KEPT,
                asked: AskedAs::Operands,
                notices: Vec::new(),
            })
        })
    }
}

/// The one sheet symbol named `name` on `sheet`.
pub(crate) fn sheet_symbol_named<'a>(
    sheet: &'a SchematicSheet,
    name: &str,
) -> Result<&'a ChildSheet, String> {
    let found: Vec<&ChildSheet> = (sheet.child_sheets.iter())
        .filter(|c| c.name == name)
        .collect();
    match found.as_slice() {
        [only] => Ok(only),
        [] => Err(format!("no sheet symbol `{name}` on this sheet")),
        many => Err(format!(
            "{} sheet symbols on this sheet are named `{name}`; rename one first",
            many.len()
        )),
    }
}

/// A point operand that must be a coordinate: a pin reference names a pin's
/// tip, which is no corner or border point of a sheet symbol.
pub(crate) fn refuse_pin_ref(operands: &OperandValues, name: &str) -> Result<(), String> {
    match operands.get(name) {
        Some(OperandValue::PinRef { .. }) => Err(format!(
            "`{name}` is a coordinate here, not a pin reference"
        )),
        _ => Ok(()),
    }
}

/// The entry `name` on `symbol` at `at`, its id from `ids`: a new name, on
/// the border (away from the corners), with a known `direction`.
fn checked_entry(
    symbol: &ChildSheet,
    at: Point,
    name: &str,
    direction: Option<&str>,
    ids: &mut dyn IdSource,
) -> Result<SheetPin, String> {
    let sheet_name = &symbol.name;
    let Some(wanted) = normalize_port_name(name) else {
        return Err("`name` is empty".to_string());
    };
    if symbol
        .pins
        .iter()
        .any(|p| normalize_port_name(&p.name) == Some(wanted))
    {
        return Err(format!(
            "sheet `{sheet_name}` already has an entry `{wanted}`"
        ));
    }
    let pin = signex_engine::new_sheet_entry(symbol, at, name, direction, ids);
    if signex_net::pt_key(&pin.position) != signex_net::pt_key(&at) {
        return Err(format!(
            "{},{} is not on the border of sheet `{sheet_name}` (away from its corners); the nearest border point is {},{}",
            at.x, at.y, pin.position.x, pin.position.y
        ));
    }
    if let Some(given) = direction
        && given.trim().to_ascii_lowercase() != pin.direction
    {
        return Err(format!(
            "`direction` must be input, output, bidirectional, tri_state or passive, not `{given}`"
        ));
    }
    Ok(pin)
}
