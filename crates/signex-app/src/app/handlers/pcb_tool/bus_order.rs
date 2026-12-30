//! Differential Pair Routing and Multi-Route asked for in full (#2470):
//! the nets, where they start and the centre line's points, planned with
//! the calls a pair or bus route's clicks make
//! (`state/commands/board_route/bus.rs`), from the board's own defaults and
//! rules. Landed by `route_order`.

use pcb_geom::CopperItem;
use signex_drc::DrcRules;
use signex_engine::pcb::draw::{self, TrackStyle};
use signex_engine::pcb::route::{
    BusMember, RouteDraft, bus_draft, bus_start, diff_pair_of, draft_fits,
};
use signex_i18n::{Translatable, ids};
use signex_types::net_class::NetClass;
use signex_types::pcb::{PcbBoard, Point, Via};
use signex_types::pcb_layer::CopperLayer;

use super::route_order::{RouteMade, RouteOrder, order_layer, tool_refusal};
use crate::app::engine_ids::next_app_id;
use crate::app::pcb_tools::BoardPlaceTool;
use crate::app::state::commands::board_route::bus::{
    BusAsk, bus_style, fit_bus_leg, member_starts, net_name,
};

/// The nets an order routes side by side: the pair of its `net`, or the
/// Multi-Route's nets; two or more.
fn order_nets(
    board: &PcbBoard,
    classes: &[NetClass],
    order: &RouteOrder,
) -> Result<Vec<u32>, Translatable> {
    let tool = order.tool;
    let nets = match (tool, order.net) {
        (BoardPlaceTool::DiffPairRouting, Some(net)) => diff_pair_of(board, classes, net)
            .ok_or_else(|| {
                let why =
                    Translatable::new(ids::PCB_ROUTE_NO_PAIR).arg("net", net_name(board, net));
                tool_refusal(tool, why)
            })?
            .nets()
            .to_vec(),
        (BoardPlaceTool::DiffPairRouting, None) => Vec::new(),
        _ => order.nets.clone(),
    };
    if nets.len() < 2 {
        return Err(tool_refusal(
            tool,
            Translatable::new(ids::PCB_ROUTE_ORDER_NETS),
        ));
    }
    Ok(nets)
}

/// Each net's start, planned as the click plans it (`member_starts`), with
/// a start via of the board's own size rather than the tool form's.
fn order_starts(
    board: &PcbBoard,
    rules: &DrcRules,
    tool: BoardPlaceTool,
    (nets, layer): (&[u32], CopperLayer),
    at: Point,
) -> Result<(Vec<BusMember>, Vec<Via>), Translatable> {
    let via_at = |anchor| draw::new_via(board, next_app_id(), anchor);
    member_starts(board, rules, (nets, layer), at, via_at).map_err(|net| {
        let why =
            Translatable::new(ids::PCB_ROUTE_MEMBER_NO_COPPER).arg("net", net_name(board, net));
        tool_refusal(tool, why)
    })
}

/// A pair or Multi-Route: the centre line from the members' start through
/// each point after the order's start, every member's tracks along it,
/// checked against the board.
pub(super) fn plan_bus(
    board: &PcbBoard,
    rules: &DrcRules,
    classes: &[NetClass],
    order: &RouteOrder,
) -> Result<RouteMade, Translatable> {
    let tool = order.tool;
    let refused = |why: String| tool_refusal(tool, why);
    let Some((&start, rest)) = order.points.split_first() else {
        return Err(tool_refusal(
            tool,
            Translatable::new(ids::PCB_ROUTE_ORDER_POINTS),
        ));
    };
    let layer = order_layer(board, order, start)?;
    let nets = order_nets(board, classes, order)?;
    let (members, start_vias) = order_starts(board, rules, tool, (&nets, layer), start)?;
    let Some(centre_start) = bus_start(&members) else {
        return Err(tool_refusal(
            tool,
            Translatable::new(ids::PCB_ROUTE_ORDER_NETS),
        ));
    };
    let ask = BusAsk {
        is_pair: tool == BoardPlaceTool::DiffPairRouting,
        nets: &nets,
        layer,
        width_mm: TrackStyle::starting_at(board, start, layer).width_mm,
        // A route from operands sets no page override (#3497).
        route_width_mm: None,
        route_gap_mm: None,
    };
    let style = bus_style(board, classes, rules, &ask);
    // Leg by leg, as the clicks plan them (`fit_bus_leg`, #3495).
    let mut centre = vec![centre_start];
    let mut fitted = None;
    for &to in rest {
        let bus = (&members[..], &style, &start_vias[..]);
        let leg = (to, order.corner);
        let (line, draft) = fit_bus_leg(board, rules, bus, &centre, leg, next_app_id)
            .map_err(|refusal| refused(refusal.to_string()))?;
        centre = line;
        fitted = Some(draft);
    }
    let draft = match fitted {
        Some(draft) => draft,
        None => {
            let tracks = bus_draft(board, &members, &centre, &style, next_app_id)
                .map_err(|refusal| refused(refusal.to_string()))?;
            let draft = RouteDraft {
                vias: start_vias,
                ..tracks
            };
            let clearance = |a: &CopperItem, b: &CopperItem| rules.clearance_between(a, b);
            draft_fits(board, &draft, &clearance, rules.widest_clearance())
                .map_err(|refusal| refused(refusal.to_string()))?;
            draft
        }
    };
    Ok(RouteMade {
        draft,
        joined: Vec::new(),
        layer,
        width_mm: style.width_mm,
        nets,
        revision: 0,
    })
}
