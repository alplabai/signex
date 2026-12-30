//! The area tools from their operands (#2470): `place_board_fill`,
//! `place_board_region`, `place_board_polygon_pour`, `place_board_keepout`
//! and `place_board_pour_cutout` on the board `document` names, on the
//! `layer` named, over the outline named (`start` and `end` for a Fill,
//! `corners` for the others, in mm from the board origin with Y up), and for
//! a copper area on the board net `net`. Each adds the zone the tool's click
//! adds for that outline (`signex_engine::pcb::area`), without the person's
//! form, as one undo step, and answers with it; a pour's answer carries its
//! fill.

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{Value, json};
use signex_engine::pcb::area::{AreaKind, AreaRefusal, named_area};
use signex_engine::pcb::{BoardEngine, draw};
use signex_i18n_ids::{MessageId, ids};
use signex_types::format::{mm_as_stored_nm, parse_pcb_layer};
use signex_types::object_id::IdSource as _;
use signex_types::pcb::{PcbBoard, Point, Zone};
use signex_types::zone_keepout::{KEEPOUT_FILL, keepout_kind_names, parse_keepout_kinds};
use uuid::Uuid;

use super::board::{BoardAnswer, BoardPlan, refused_under};
use super::board_layers::board_copper_names;
use super::{CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::core::typed_mm::mm_corners;
use crate::app::state::pour_report::pour_report;
use crate::app::state::queries::text;
use crate::app::state::{DocumentState, DrcSetup};

impl DocumentState {
    /// `place_board_fill document=<board> layer=<copper> start=x,y end=x,y
    /// [net=..]`.
    pub(super) fn plan_place_board_fill(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let label = ids::PCB_TOOL_FILL;
        plan_area(self, call, operands, AreaKind::Fill, label).map_err(not_placed)
    }

    /// `place_board_region document=<board> layer=<copper> corners=..
    /// [net=..]`.
    pub(super) fn plan_place_board_region(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let label = ids::PCB_TOOL_REGION;
        plan_area(self, call, operands, AreaKind::SolidRegion, label).map_err(not_placed)
    }

    /// `place_board_keepout document=<board> layer=<copper or keep-out>
    /// corners=.. [forbids=<kinds>]` (#4355).
    pub(super) fn plan_place_board_keepout(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let label = ids::PCB_TOOL_KEEPOUT;
        plan_area(self, call, operands, AreaKind::Keepout, label).map_err(not_placed)
    }

    /// `place_board_polygon_pour document=<board> layer=<copper> corners=..
    /// [net=..]`.
    pub(super) fn plan_place_board_polygon_pour(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let label = ids::PCB_TOOL_POLYGON_POUR;
        plan_area(self, call, operands, AreaKind::PolygonPour, label).map_err(not_placed)
    }

    /// `place_board_pour_cutout document=<board> layer=<copper> corners=..`.
    pub(super) fn plan_place_board_pour_cutout(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let label = ids::PCB_TOOL_POUR_CUTOUT;
        plan_area(self, call, operands, AreaKind::PourCutout, label).map_err(not_placed)
    }
}

/// `refusal` under the area commands' "not placed" line.
fn not_placed(refusal: PlanRefusal) -> PlanRefusal {
    refused_under(ids::PCB_AREA_COMMAND_REFUSED, refusal)
}

/// Plan the area of `kind` the operands make, in an undo step named `label`.
fn plan_area(
    docs: &DocumentState,
    call: &CommandCall,
    operands: &OperandValues,
    kind: AreaKind,
    label: MessageId,
) -> Result<CommandPlan, PlanRefusal> {
    let (path, board) = docs.editable_output_board(call, operands)?;
    let id = (&call.ids).next_id();
    let zone = new_zone(board, kind, operands, id)?;
    let setup = docs.drc_setup(docs.board_project(&path, None));
    Ok(CommandPlan::Board(BoardPlan {
        board: path,
        commands: vec![draw::place_zone(zone)],
        label: Some(label),
        refused_as: Some(ids::PCB_AREA_COMMAND_REFUSED),
        logs_refusal: false,
        notices: Vec::new(),
        answer: BoardAnswer::read(move |path, engine, _| {
            area_answer(path, engine, &setup, kind, id)
        }),
    }))
}

fn point(operands: &OperandValues, name: &str) -> Option<Point> {
    match operands.get(name) {
        Some(OperandValue::Point(x, y)) => Some(Point::new(*x, *y)),
        _ => None,
    }
}

/// The outline the operands name, in the board's own coordinates. A corner
/// the board file cannot store is refused (#2985).
fn outline(
    board: &PcbBoard,
    kind: AreaKind,
    operands: &OperandValues,
) -> Result<Vec<Point>, String> {
    let origin = board.options.origin;
    let points = if kind == AreaKind::Fill {
        let (Some(start), Some(end)) = (point(operands, "start"), point(operands, "end")) else {
            return Err("a fill needs the operands `start` and `end`".to_string());
        };
        draw::rectangle(origin.from_user(start), origin.from_user(end))
    } else {
        let raw = text(operands, "corners").ok_or("this area needs the operand `corners`")?;
        let corners = mm_corners(raw)?;
        corners.into_iter().map(|p| origin.from_user(p)).collect()
    };
    let stored = |p: &Point| mm_as_stored_nm(p.x).is_some() && mm_as_stored_nm(p.y).is_some();
    if !points.iter().all(stored) {
        return Err("a corner is outside what the board file can store".to_string());
    }
    Ok(points)
}

/// The net `net` names on `board`: `None` when it is left out, `Some(0)`
/// for an empty name (no net).
pub(super) fn named_net(board: &PcbBoard, operands: &OperandValues) -> Result<Option<u32>, String> {
    let Some(name) = text(operands, "net") else {
        return Ok(None);
    };
    if name.trim().is_empty() {
        return Ok(Some(0));
    }
    pcb_geom::net_named(board, name)
        .map(Some)
        .ok_or_else(|| format!("the board has no net named `{name}`"))
}

/// The zone `id` the operands of `kind` make on `board`.
fn new_zone(
    board: &PcbBoard,
    kind: AreaKind,
    operands: &OperandValues,
    id: Uuid,
) -> Result<Zone, String> {
    let token = text(operands, "layer").ok_or("needs the operand `layer`")?;
    let layer = parse_pcb_layer(token.trim()).ok_or_else(|| {
        format!(
            "`{token}` is not a board layer name; its copper layers are {}",
            board_copper_names(board)
        )
    })?;
    let outline = outline(board, kind, operands)?;
    let net = named_net(board, operands)?;
    // #4355: a keepout may name what it keeps out; left out, all copper.
    let forbids = match (kind, text(operands, "forbids")) {
        (AreaKind::Keepout, Some(list)) => Some(parse_keepout_kinds(list)?),
        (_, Some(_)) => return Err("only a keepout takes the operand `forbids`".to_string()),
        (_, None) => None,
    };
    let mut zone = named_area(board, kind, id, outline, layer, net).map_err(|why| match why {
        // A layer the area cannot go on lists the board's copper (#4117).
        AreaRefusal::NeedsCopper | AreaRefusal::LayerNotOnBoard => {
            format!("{why}; its copper layers are {}", board_copper_names(board))
        }
        _ => why.to_string(),
    })?;
    if let Some(kinds) = forbids {
        zone.set_keepout_kinds(kinds);
    }
    Ok(zone)
}

/// The area `id` as an answer carries it, with a pour's fill kept the edge
/// gaps of `setup` (#4299).
fn area_answer(
    path: &Path,
    engine: &BoardEngine,
    setup: &DrcSetup,
    kind: AreaKind,
    id: Uuid,
) -> Value {
    let board = engine.board();
    let zone = board.zones.iter().find(|zone| zone.uuid == id);
    let mut answer = json!({
        "document": path.display().to_string(),
        "id": id.to_string(),
        "kind": kind.id(),
        "layer": zone.map(|z| z.layer.as_str()),
        "net": zone.map(|z| z.net),
        "net_name": zone.map(|z| z.net_name.as_str()),
        "revision": engine.revision(),
        "zone": zone.and_then(|z| serde_json::to_value(z).ok()),
    });
    // #4355: a keepout answers what it keeps out, by name.
    if let Some(zone) = zone.filter(|z| z.fill_type == KEEPOUT_FILL) {
        answer["forbids"] = json!(keepout_kind_names(zone.keepout_kinds()));
    }
    if zone.is_some_and(Zone::is_pour) {
        let fills = pcb_geom::zone_fills_keeping_edges(board, &setup.pour_edge_gaps(board));
        let report = pour_report(board, &fills, Some(&BTreeSet::from([id])));
        answer["fill"] = report.into_iter().next().unwrap_or(Value::Null);
    }
    answer
}
