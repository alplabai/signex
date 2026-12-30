//! The board Tools commands (#2408, #2409) on the board `document` names:
//! Via Stitching, Add and Remove Teardrops, Board Shape, Keepout and Arrange
//! in Box. Each takes the items it acts on by uuid (`id`, `ids`) or by point
//! (`start`, `end`), never by the person's selection, builds the edit in
//! `signex_engine::pcb::board_tools` as one undo step and answers with what
//! it did (`ToolReport`). Copper keeps the clearance a design rule check of
//! the board applies. Behaviour: `docs/PCB_TOOLS.md`, "Board Tools".

use std::collections::BTreeSet;
use std::path::Path;

use signex_drc::DrcRules;
use signex_engine::pcb::board_tools::{
    StitchArea, ToolEdit, ToolRefusal, add_teardrops, arrange_in_box, default_stitch_pitch_mm,
    keepout_from_selection, outline_from_tracks, remove_teardrops, stitch_vias_keeping_edges,
};
use signex_i18n_ids::{Translatable, ids};
use signex_types::object_id::IdSource as _;
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::board::{BoardAnswer, BoardPlan};
use super::board_outline::{point, tools_board};
use super::footprints::footprint_ids;
use super::{CommandCall, CommandPlan, PlanRefusal, targets};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::DocumentState;
use crate::app::state::queries::text;

impl DocumentState {
    /// `stitch_vias document=.. (id=<zone> | start=x,y end=x,y) net=? pitch=?`.
    /// The vias land on the pours as filled, their edge gaps kept (#4382).
    pub(super) fn plan_stitch_vias(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = tools_board(self, call)?;
        let rules = clearance_rules(self, path, board)?;
        let zone = zone_id(operands)?;
        let corners = (point(operands, "start")?, point(operands, "end")?);
        let area = match (zone, corners) {
            (Some(zone), (None, None)) => StitchArea::Zone(zone),
            (None, (Some(a), Some(b))) => StitchArea::Rect(a, b),
            _ => {
                let reason = "name the area with `id` (a zone) or with `start` and `end`";
                return Err(reason.to_string().into());
            }
        };
        let pitch = match operands.get("pitch") {
            Some(OperandValue::Length(mm)) => *mm,
            _ => default_stitch_pitch_mm(board),
        };
        let built = stitch_vias_keeping_edges(
            board,
            area,
            net(board, operands)?,
            pitch,
            |a, b| rules.net_pair_clearance(a, b),
            &rules.pour_edge_gaps(board),
            || (&call.ids).next_id(),
        );
        plan_tool(path, built)
    }

    /// `add_teardrops document=.. net=?`.
    pub(super) fn plan_add_teardrops(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = tools_board(self, call)?;
        let rules = clearance_rules(self, path, board)?;
        let nets = net(board, operands)?.map(|net| BTreeSet::from([net]));
        let built = add_teardrops(
            board,
            nets.as_ref(),
            |a, b| rules.net_pair_clearance(a, b),
            || (&call.ids).next_id(),
        );
        plan_tool(path, built)
    }

    /// `remove_teardrops document=.. net=?`.
    pub(super) fn plan_remove_teardrops(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = tools_board(self, call)?;
        let nets = net(board, operands)?.map(|net| BTreeSet::from([net]));
        plan_tool(path, remove_teardrops(board, nets.as_ref()))
    }

    /// `board_shape_from_selection document=.. ids=<lines>`.
    pub(super) fn plan_board_shape_from_selection(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = tools_board(self, call)?;
        let lines = targets(operands);
        refuse_unknown(lines, |id| is_track(board, id))?;
        let lines: BTreeSet<Uuid> = lines.iter().copied().collect();
        plan_tool(path, outline_from_tracks(board, &lines))
    }

    /// `keepout_from_selection document=.. ids=<zones or lines>`. Zones and
    /// lines together are refused: the keepout is made from the zones alone,
    /// so the lines would be skipped without a word.
    pub(super) fn plan_keepout_from_selection(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = tools_board(self, call)?;
        let named = targets(operands);
        refuse_unknown(named, |id| is_track(board, id) || is_zone(board, id))?;
        let zones: BTreeSet<Uuid> = (named.iter().copied())
            .filter(|id| is_zone(board, *id))
            .collect();
        if !zones.is_empty() && named.iter().any(|id| is_track(board, *id)) {
            let reason = Translatable::new(ids::BOARD_KEEPOUT_MIXED);
            return Err(PlanRefusal::Named(reason));
        }
        let lines: BTreeSet<Uuid> = named.iter().copied().collect();
        let id = (&call.ids).next_id();
        plan_tool(path, keepout_from_selection(board, &zones, &lines, id))
    }

    /// `arrange_in_box document=.. ids=<components> start=x,y end=x,y`; `ids`
    /// names each component by uuid or by designator.
    pub(super) fn plan_arrange_in_box(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = tools_board(self, call)?;
        let named = footprint_ids(self, path, operands).transpose()?;
        let components: BTreeSet<Uuid> = named.unwrap_or_default().into_iter().collect();
        let (Some(a), Some(b)) = (point(operands, "start")?, point(operands, "end")?) else {
            return Err("the box needs `start` and `end`".to_string().into());
        };
        plan_tool(path, arrange_in_box(board, &components, a, b))
    }
}

/// The plan of the edit `built` on the board at `path`, answered with its
/// report.
pub(super) fn plan_tool(
    path: &Path,
    built: Result<ToolEdit, ToolRefusal>,
) -> Result<CommandPlan, PlanRefusal> {
    let ToolEdit { commands, report } = built.map_err(|refusal| refusal.to_string())?;
    let answer = serde_json::to_value(&report).map_err(|error| error.to_string())?;
    Ok(CommandPlan::Board(BoardPlan {
        board: path.to_path_buf(),
        commands,
        label: None,
        refused_as: None,
        logs_refusal: false,
        notices: Vec::new(),
        // Not `Planned`: the report's `changed` lists items, and the router
        // would put its own flag in its place.
        answer: BoardAnswer::read(move |_, _, _| answer),
    }))
}

/// The rules a design rule check of `board` applies. A clearance that cannot
/// be read is refused, never replaced by a default.
pub(super) fn clearance_rules(
    docs: &DocumentState,
    path: &Path,
    board: &PcbBoard,
) -> Result<DrcRules, String> {
    docs.board_design_rules(path, board)
        .map(|(rules, _)| rules)
        .map_err(|why| ToolRefusal::Rules(why).to_string())
}

/// The zone the text operand `id` names, if any: empty comma parts are
/// skipped and a zone named twice is one, as before #2326.
fn zone_id(operands: &OperandValues) -> Result<Option<Uuid>, String> {
    let parts = (text(operands, "id").unwrap_or_default().split(','))
        .map(str::trim)
        .filter(|part| !part.is_empty());
    let zones = parts
        .map(|part| Uuid::parse_str(part).map_err(|_| format!("`{part}` in `id` is not a uuid")))
        .collect::<Result<BTreeSet<Uuid>, String>>()?;
    if zones.len() > 1 {
        return Err("`id` names one zone".to_string());
    }
    Ok(zones.first().copied())
}

/// The net the operand `net` names on `board`, by its name.
fn net(board: &PcbBoard, operands: &OperandValues) -> Result<Option<u32>, String> {
    let Some(name) = text(operands, "net") else {
        return Ok(None);
    };
    (board.nets.iter().find(|net| net.name == name))
        .map(|net| Some(net.number))
        .ok_or_else(|| ToolRefusal::UnknownNet(name.to_string()).to_string())
}

/// Refused whole when an id of `named` names nothing the tool acts on
/// (#2326): a command never runs on the rest and skips one.
pub(super) fn refuse_unknown(
    named: &[Uuid],
    acts_on: impl Fn(Uuid) -> bool,
) -> Result<(), PlanRefusal> {
    match named.iter().find(|id| !acts_on(**id)) {
        Some(id) => Err(PlanRefusal::Named(
            Translatable::new(ids::BOARD_TARGET_UNKNOWN).arg("id", id.to_string()),
        )),
        None => Ok(()),
    }
}

pub(super) fn is_track(board: &PcbBoard, id: Uuid) -> bool {
    board.segments.iter().any(|s| s.uuid == id)
}

fn is_zone(board: &PcbBoard, id: Uuid) -> bool {
    board.zones.iter().any(|z| z.uuid == id)
}
