//! `swap_schematic_pins document=.. (ids=.. | designator=..) pins=a,b` and
//! `swap_schematic_gates document=.. (ids=.. | designator=..) units=a,b`
//! (#1261): two pins of a part, or two of its gates, trade nets on the named
//! sheet as one undo step. The Part Actions rows run them too, naming the part
//! by uuid. Only the sheet changes; Update PCB carries the swap to the board.
//! Rules: `docs/PCB_TOOLS.md`, "Pin and gate swap".

use std::path::Path;

use serde_json::json;
use signex_engine::Command;
use signex_engine::part_swap::{SheetSwap, SheetSwapRequest, swap_on_sheet};
use signex_i18n_ids::{MessageId, Translatable, command_ids, ids};
use signex_types::schematic::SchematicSheet;
use uuid::Uuid;

use super::part_members::{pair, unit_pair};
use super::{
    AskedAs, CommandCall, CommandPlan, PlanRefusal, RunShown, SheetAnswer, SheetPlan, named,
};
use crate::app::core::event::{Notice, NoticeLevel};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::DocumentState;

impl DocumentState {
    pub(super) fn plan_swap_schematic_pins(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let request =
            pair(operands.get("pins"), "pins", false).map(|(a, b)| SheetSwapRequest::Pins(a, b));
        let plan = swap_plan(self, call, operands, request);
        said_as(command_ids::CMD_MENU_SWAP_SCHEMATIC_PINS, plan)
    }

    pub(super) fn plan_swap_schematic_gates(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let request = unit_pair(operands.get("units")).map(|(a, b)| SheetSwapRequest::Gates(a, b));
        let plan = swap_plan(self, call, operands, request);
        said_as(command_ids::CMD_MENU_SWAP_SCHEMATIC_GATES, plan)
    }
}

/// `plan`, any refusal of it said as "`what` did nothing: why".
fn said_as(
    what: MessageId,
    plan: Result<SheetPlan, PlanRefusal>,
) -> Result<CommandPlan, PlanRefusal> {
    let refused_as =
        Translatable::new(ids::PCB_PART_SWAP_REFUSED).arg("what", Translatable::new(what));
    match plan {
        Ok(plan) => Ok(CommandPlan::SheetSaidAs { plan, refused_as }),
        Err(reason) => Err(PlanRefusal::SaidAs {
            refused_as,
            reason: Box::new(reason),
        }),
    }
}

/// The swap on the named sheet; no command when nothing ends on either pin.
/// What bars the sheet is said before what the person is doing there and
/// before the part's own rule.
fn swap_plan(
    docs: &DocumentState,
    call: &CommandCall,
    operands: &OperandValues,
    request: Result<SheetSwapRequest, String>,
) -> Result<SheetPlan, PlanRefusal> {
    let sheet = named(call)?.sheet("a schematic swap")?;
    let request = request?;
    let engine =
        (docs.engines.get(sheet)).ok_or_else(|| format!("{} is not loaded", sheet.display()))?;
    let symbol = part_on(engine.document(), operands)?;
    let on_sheet = |reason: String| PlanRefusal::OnSheet {
        sheet: sheet.to_path_buf(),
        reason: Box::new(reason.into()),
    };
    if let Some(busy) = &call.person_busy {
        return Err(on_sheet(busy.clone()));
    }
    let swap = swap_on_sheet(engine.document(), symbol, &request)
        .map_err(|refusal| on_sheet(refusal.to_string()))?;
    Ok(planned(sheet, swap, request))
}

fn planned(sheet: &Path, swap: SheetSwap, request: SheetSwapRequest) -> SheetPlan {
    let line = match (&request, &swap.sheet) {
        (SheetSwapRequest::Gates(..), _) => ids::PCB_SCHEMATIC_GATES_SWAPPED,
        (SheetSwapRequest::Pins(..), Some(_)) => ids::PCB_SCHEMATIC_PINS_SWAPPED,
        (SheetSwapRequest::Pins(..), None) => ids::PCB_SCHEMATIC_SWAP_NOTHING,
    };
    let (kind, a, b) = match request {
        SheetSwapRequest::Pins(a, b) => ("pins", a, b),
        SheetSwapRequest::Gates(a, b) => ("gates", a.to_string(), b.to_string()),
    };
    let answer = json!({
        "document": sheet.display().to_string(),
        "designator": swap.designator,
        "kind": kind,
        "swapped": [a, b],
        "pairs": swap.pairs,
        "changed": false,
    });
    let said = Translatable::new(line)
        .arg("designator", swap.designator)
        .arg("a", a)
        .arg("b", b);
    let replaced = swap.sheet.map(|document| Command::ReplaceDocument {
        document: Box::new(document),
    });
    SheetPlan {
        sheet: sheet.to_path_buf(),
        commands: replaced.into_iter().collect(),
        answer: SheetAnswer::Planned(answer),
        shown: RunShown::ONE_EDIT,
        asked: AskedAs::Operands,
        notices: vec![Notice::new(NoticeLevel::Info, said)],
    }
}

/// The placed unit the operands name on `doc`: `ids` (one uuid) or
/// `designator`, exactly one of the two. A blank `designator` is not given;
/// a designator carried by two parts of the sheet is refused.
fn part_on(doc: &SchematicSheet, operands: &OperandValues) -> Result<Uuid, String> {
    let designator = match operands.get("designator") {
        Some(OperandValue::Text(text)) if !text.trim().is_empty() => Some(text.trim()),
        _ => None,
    };
    let ids = match operands.get("ids") {
        Some(OperandValue::Targets(ids)) => Some(ids.as_slice()),
        _ => None,
    };
    let is_part = |id: &Uuid| doc.symbols.iter().any(|s| s.uuid == *id && !s.is_power);
    match (ids, designator) {
        (Some(_), Some(_)) => Err("name the part by `ids` or by `designator`, not both".into()),
        (None, None) => {
            Err("name the part by `ids` (a placed unit's uuid) or by `designator`".into())
        }
        (Some([id]), None) if is_part(id) => Ok(*id),
        (Some([id]), None) => Err(format!("no part {id} on this sheet")),
        (Some(many), None) => Err(format!(
            "`ids` names one placed unit of the part, not {}",
            many.len()
        )),
        (None, Some(designator)) => part_by_designator(doc, designator),
    }
}

fn part_by_designator(doc: &SchematicSheet, designator: &str) -> Result<Uuid, String> {
    let named: Vec<Uuid> = doc
        .symbols
        .iter()
        .filter(|s| !s.is_power && s.reference.trim() == designator)
        .map(|s| s.uuid)
        .collect();
    let first = *named
        .first()
        .ok_or_else(|| format!("no part {designator} on this sheet"))?;
    let part = signex_engine::placed_unit_ids(doc, first);
    if named.iter().all(|id| part.contains(id)) {
        Ok(first)
    } else {
        Err(format!(
            "{designator} names more than one part on this sheet; name a unit by `ids`"
        ))
    }
}
