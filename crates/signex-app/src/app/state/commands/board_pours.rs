//! A polygon pour's corners (#2578), fill (#2579) and fill rules (priority,
//! islands, necks, edge clearance) on the board `document` names, never on
//! the active tab. Each runs the zone edits the pour's Properties rows run,
//! as one undo step, and answers with what the pours then hold. Behaviour:
//! `docs/PCB_TOOLS.md`.

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{Value, json};
use signex_engine::pcb::primitive_edit::{ZoneEdit, zone_edits_command};
use signex_i18n_ids::{MessageId, ids};
use signex_types::pcb::PcbBoard;
use signex_types::zone_pour_shape::{PourCorners, PourFillMode};
use uuid::Uuid;

use super::board::{BoardAnswer, item_ids, labelled_edit, refused_under};
use super::board_rules::{check_pours, is_pour, number};
use super::{CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::operand_mm::operand_mm_or_zero;
use crate::app::core::operand_value::OperandValues;
use crate::app::state::pour_report::pour_report;
use crate::app::state::queries::{flag, text};
use crate::app::state::{DocumentState, DrcSetup};

impl DocumentState {
    /// `set_pour_corners document=.. ids=.. corners=sharp|rounded|chamfer
    /// [corner_size=<mm>]`: the pours' Corners, and their Corner Size when
    /// given (0 or more).
    pub(super) fn plan_set_pour_corners(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        const WHAT: &str = "`set_pour_corners`";
        let token = text(operands, "corners")
            .map(str::trim)
            .ok_or_else(|| format!("{WHAT} needs the operand `corners`"))?;
        let corners = PourCorners::from_token(token)
            .ok_or_else(|| format!("`{token}` is not a corner style (sharp, rounded, chamfer)"))?;
        let mut edits = vec![ZoneEdit::Corners(corners)];
        edits.extend(length(operands, "corner_size")?.map(ZoneEdit::CornerSize));
        let label = ids::PCB_PRIM_POUR_CORNERS;
        plan_shape(self, call, operands, WHAT, &edits, label)
    }

    /// `set_pour_fill document=.. ids=.. fill=solid|hatched [width=<mm>]
    /// [gap=<mm>]`: the pours' Fill Mode, and their hatch width and gap when
    /// given (0 or more; 0 uses the default). There is no `none`: an outline
    /// that holds no copper is a shelved pour.
    pub(super) fn plan_set_pour_fill(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        const WHAT: &str = "`set_pour_fill`";
        let token = text(operands, "fill")
            .map(str::trim)
            .ok_or_else(|| format!("{WHAT} needs the operand `fill`"))?;
        let mode = PourFillMode::from_token(token).ok_or_else(|| {
            format!(
                "`{token}` is not a pour fill (solid, hatched); a pour that keeps \
                 only its outline is shelved"
            )
        })?;
        let mut edits = vec![ZoneEdit::FillMode(mode)];
        edits.extend(length(operands, "width")?.map(ZoneEdit::HatchWidth));
        edits.extend(length(operands, "gap")?.map(ZoneEdit::HatchGap));
        let label = ids::PCB_PRIM_POUR_FILL_MODE;
        plan_shape(self, call, operands, WHAT, &edits, label)
    }

    /// `set_pour_properties document=.. ids=.. [priority=..]
    /// [islands_below=..] [neck_width=..] [dead_copper=..]
    /// [edge_clearance=<mm>|rule]`: a value left out is kept.
    pub(super) fn plan_set_pour_properties(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.board_for(call, operands, "`set_pour_properties`")?;
        let pours = item_ids(operands)?;
        let edits = property_edits(operands)?;
        if let Some(id) = pours.iter().find(|id| !is_pour(board, **id)) {
            return Err(format!("{id} is not a polygon pour of the board").into());
        }
        let command =
            zone_edits_command(board, pours, &edits).map_err(|refusal| refusal.to_string())?;
        let held = pours.to_vec();
        let answer =
            BoardAnswer::read(move |path, engine, _| pour_properties(path, engine.board(), &held));
        labelled_edit(path, board, command, ids::PCB_PRIM_POUR_TITLE, answer)
    }
}

/// Plan `edits` of the pours `ids` names, for the command `what`, in an undo
/// step named `label`, answered with the pours' shape and fill.
fn plan_shape(
    docs: &DocumentState,
    call: &CommandCall,
    operands: &OperandValues,
    what: &str,
    edits: &[ZoneEdit],
    label: MessageId,
) -> Result<CommandPlan, PlanRefusal> {
    let (path, board) = docs.board_for(call, operands, what)?;
    let pours = item_ids(operands)?;
    check_pours(board, pours)?;
    let command = zone_edits_command(board, pours, edits).map_err(|refusal| refusal.to_string())?;
    let held: BTreeSet<Uuid> = pours.iter().copied().collect();
    let setup = docs.drc_setup(docs.board_project(path, None));
    let answer =
        BoardAnswer::read(move |path, engine, _| pour_shapes(path, engine.board(), &setup, &held));
    labelled_edit(path, board, command, label, answer)
}

/// The optional length operand `name`, in mm, 0 or more (the engine refuses
/// a negative one too).
fn length(operands: &OperandValues, name: &str) -> Result<Option<f64>, String> {
    text(operands, name)
        .map(|raw| {
            operand_mm_or_zero(raw).ok_or_else(|| {
                format!(
                    "`{name}` must be a length of 0 mm or more the board can store, not `{raw}`"
                )
            })
        })
        .transpose()
}

/// The pour edits `set_pour_properties` asks for, in Properties' row order.
fn property_edits(operands: &OperandValues) -> Result<Vec<ZoneEdit>, PlanRefusal> {
    let mut edits = Vec::new();
    edits.extend(number(operands, "priority")?.map(ZoneEdit::Priority));
    edits.extend(number(operands, "islands_below")?.map(ZoneEdit::MinIslandArea));
    edits.extend(number(operands, "neck_width")?.map(ZoneEdit::NeckWidth));
    edits.extend(flag(operands, "dead_copper").map(ZoneEdit::RemoveDeadIslands));
    edits.extend(edge_clearance(operands)?.map(ZoneEdit::EdgeClearance));
    if edits.is_empty() {
        let reason = "`set_pour_properties` needs at least one of `priority`, \
                      `islands_below`, `neck_width`, `dead_copper` and `edge_clearance`";
        return Err(reason.to_string().into());
    }
    Ok(edits)
}

/// The pour's own edge clearance (#4380); `Some(None)` for `rule`, which
/// clears it.
fn edge_clearance(operands: &OperandValues) -> Result<Option<Option<f64>>, PlanRefusal> {
    const NAME: &str = "edge_clearance";
    if text(operands, NAME).map(str::trim) == Some("rule") {
        return Ok(Some(None));
    }
    number(operands, NAME)
        .map(|mm| mm.map(Some))
        .map_err(|refusal| refused_under(ids::PCB_PRIM_POUR_EDGE_CLEARANCE_UNREAD, refusal))
}

/// What each pour in `pours` holds: its corners, fill and hatch, and what
/// its fill, kept the edge gaps of `setup`, came to.
fn pour_shapes(path: &Path, board: &PcbBoard, setup: &DrcSetup, pours: &BTreeSet<Uuid>) -> Value {
    let fills = pcb_geom::zone_fills_keeping_edges(board, &setup.pour_edge_gaps(board));
    let mut report = pour_report(board, &fills, Some(pours));
    for entry in &mut report {
        let zone = board
            .zones
            .iter()
            .find(|z| entry["zone"].as_str() == Some(z.uuid.to_string().as_str()));
        if let (Some(zone), Some(fields)) = (zone, entry.as_object_mut()) {
            fields.insert("corners".into(), json!(zone.corners.token()));
            fields.insert("corner_size".into(), json!(zone.corner_size));
            fields.insert("fill".into(), json!(zone.fill_mode.token()));
            fields.insert("hatch_width".into(), json!(zone.hatch_width));
            fields.insert("hatch_gap".into(), json!(zone.hatch_gap));
        }
    }
    json!({ "document": path, "pours": report })
}

/// The fill rules of `pours` as the board holds them.
fn pour_properties(path: &Path, board: &PcbBoard, pours: &[Uuid]) -> Value {
    let pours: Vec<Value> = board
        .zones
        .iter()
        .filter(|z| pours.contains(&z.uuid))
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
        .collect();
    json!({ "document": path, "pours": pours })
}
