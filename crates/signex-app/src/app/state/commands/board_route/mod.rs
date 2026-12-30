//! The planning of a board route (#2389), from the board, the route's draft
//! so far and the rules it keeps: one leg and the via at its end here, a pair
//! or bus in `bus`, gloss while routing in `gloss`. The routing tools' clicks
//! and their operand forms plan with the same functions; a route or a via
//! asked for in full is read in `operands`, planned in `order`, `pair_order`
//! and `via`, and its commands are in `plan`. Ids come from the caller.
//! Rules: `docs/PCB_TOOLS.md`, "Interactive Routing".

use pcb_geom::CopperItem;
use signex_drc::DrcRules;
use signex_engine::pcb::draw::TrackStyle;
use signex_engine::pcb::placement::grid_step_mm;
use signex_engine::pcb::route::{
    LegRequest, LoopRemoval, RouteDraft, RouteMode, RouteRefusal, RouteRules, RoutedLeg,
    SEARCH_BUDGET, loop_removal_keeping_edges, route_leg, via_fits,
};
use signex_engine::pcb::{BoardCommand, BoardItemId};
use signex_i18n_ids::{MessageId, ids};
use signex_types::corner::CornerRule;
use signex_types::net_class::{NetClass, first_matching_class};
use signex_types::pcb::{PCB_GRID_MM, PcbBoard, Via};
use uuid::Uuid;

pub(crate) mod answer;
pub(crate) mod bus;
pub(crate) mod gloss;
pub(crate) mod operands;
pub(crate) mod order;
mod pair_order;
pub(crate) mod plan;
pub(crate) mod route_tool;
mod selected_gloss;
mod via;

/// Route `leg` after `draft` with the route's rules, in the corner rule and
/// mode given, expanding at most `budget` lattice points.
pub(crate) fn route_on(
    board: &PcbBoard,
    draft: &RouteDraft,
    rules: &DrcRules,
    leg: LegRequest,
    (corner, mode, budget): (CornerRule, RouteMode, usize),
    ids: impl FnMut() -> Uuid,
) -> Result<RoutedLeg, RouteRefusal> {
    let clearance = |a: &CopperItem, b: &CopperItem| rules.clearance_between(a, b);
    let route = RouteRules {
        clearance: &clearance,
        reach: rules.widest_clearance(),
        corner,
        mode,
        grid_mm: search_grid_mm(board),
        budget,
    };
    route_leg(board, draft, leg, &route, ids)
}

/// The step a route's walkaround searches on: the board's grid, but never
/// coarser than the default, so a coarse view grid cannot close a gap the
/// route fits through. The route's ends stay where snap put them.
fn search_grid_mm(board: &PcbBoard) -> f64 {
    grid_step_mm(board).min(PCB_GRID_MM)
}

/// The rules a pair or bus leg is routed by on `board`: `rules`'s
/// clearances, the corner rule given, walking around other nets.
fn walk_rules<'a>(
    board: &PcbBoard,
    clearance: &'a pcb_geom::route::ClearanceRule<'a>,
    rules: &DrcRules,
    corner: CornerRule,
) -> RouteRules<'a> {
    RouteRules {
        clearance,
        reach: rules.widest_clearance(),
        corner,
        mode: RouteMode::Walkaround,
        grid_mm: search_grid_mm(board),
        budget: SEARCH_BUDGET,
    }
}

/// `leg`, and after it the via at its end when there is one, checked
/// against the board with the route so far and the leg on it.
pub(crate) fn with_end_via(
    board: &PcbBoard,
    draft: &RouteDraft,
    rules: &DrcRules,
    leg: RoutedLeg,
    via: Option<Via>,
    corner: CornerRule,
) -> Result<Vec<RoutedLeg>, RouteRefusal> {
    let Some(via) = via else {
        return Ok(vec![leg]);
    };
    let mut draft = draft.clone();
    draft.add(leg.clone());
    let clearance = |a: &CopperItem, b: &CopperItem| rules.clearance_between(a, b);
    let route = walk_rules(board, &clearance, rules, corner);
    via_fits(board, &draft, &via, &route)?;
    let end = RoutedLeg {
        via: Some(via),
        ..RoutedLeg::default()
    };
    Ok(vec![leg, end])
}

/// [`with_end_via`], except that a leg that stopped short of an obstacle
/// (#3497) ends where it stopped, with no end via.
pub(crate) fn with_end_via_unless_stopped(
    board: &PcbBoard,
    draft: &RouteDraft,
    rules: &DrcRules,
    leg: RoutedLeg,
    via: Option<Via>,
    corner: CornerRule,
) -> Result<Vec<RoutedLeg>, RouteRefusal> {
    if leg.stopped_at.is_some() {
        return Ok(vec![leg]);
    }
    with_end_via(board, draft, rules, leg, via, corner)
}

/// The width a route of `style`'s net takes: its net class's track width,
/// else the board's, held within the written rules' minimum and maximum on
/// its layer.
pub(crate) fn rule_width(
    board: &PcbBoard,
    classes: &[NetClass],
    rules: &DrcRules,
    style: &TrackStyle,
) -> f64 {
    let class_width = board
        .nets
        .iter()
        .find(|net| net.number == style.net)
        .and_then(|net| first_matching_class(classes, &net.name))
        .map(|class| class.trace_width)
        .filter(|width| width.is_finite() && *width > 0.0);
    let layers = 1 << pcb_geom::layer_bit(style.layer);
    let (min, max) = rules.track_width_limits(style.net, layers);
    let mut width = class_width.unwrap_or(style.width_mm);
    if let Some(max) = max {
        width = width.min(pcb_geom::nm_to_mm(max));
    }
    if let Some(min) = min {
        width = width.max(pcb_geom::nm_to_mm(min));
    }
    width
}

/// `via` grown to the smallest copper diameter and drill the written rules
/// allow for its net, its copper never narrower than its drill.
pub(crate) fn rule_via(mut via: Via, rules: &DrcRules) -> Via {
    let (diameter, drill) = rules.via_size_limits(via.net, pcb_geom::via_layers(&via));
    if let Some(min) = diameter {
        via.diameter = via.diameter.max(pcb_geom::nm_to_mm(min));
    }
    if let Some(min) = drill {
        via.drill = via.drill.max(pcb_geom::nm_to_mm(min));
    }
    via.diameter = via.diameter.max(via.drill);
    via
}

/// The Messages line for a leg that was not routed.
pub(crate) fn refusal_line(refusal: RouteRefusal) -> MessageId {
    match refusal {
        RouteRefusal::Blocked => ids::PCB_ROUTE_BLOCKED,
        RouteRefusal::ViaBlocked => ids::PCB_ROUTE_VIA_BLOCKED,
        RouteRefusal::Unrepresentable => ids::PCB_ROUTE_UNREPRESENTABLE,
        RouteRefusal::BoardChanged => ids::PCB_ROUTE_BOARD_CHANGED,
        RouteRefusal::TooSharp => ids::PCB_ROUTE_TOO_SHARP,
    }
}

/// The commands that land `draft` (the glossed draft when it was glossed,
/// #3498) on `board` for the nets `nets`, with the old runs `loops` takes
/// off, judged on that draft; and those runs' items. The tracks gloss
/// merged away and the old runs go in ONE removal. The island check fills
/// the pours keeping `gaps`, the board-edge clearance they keep (#4382).
pub(crate) fn route_commands(
    board: &PcbBoard,
    draft: &RouteDraft,
    nets: &[u32],
    loops: LoopRemoval,
    gaps: &pcb_geom::EdgeGaps,
) -> (Vec<BoardCommand>, Vec<BoardItemId>) {
    let removed = loop_removal_keeping_edges(board, draft, nets, loops, gaps);
    (draft.commands_removing(&removed), removed)
}

#[cfg(test)]
mod tests;
