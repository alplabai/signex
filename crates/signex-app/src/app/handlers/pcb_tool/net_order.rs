//! A whole net routed in one order (#4118): `route_net` routes every
//! unrouted connection of one net, the shortest first
//! (`NetUnrouted::shortest_first`), each as Interactive Routing's order
//! from pad to pad, planned and landed as a route order is
//! (`route_order::plan_route`), on the board the
//! connections before it leave. A connection the router cannot route keeps
//! its reason and the others go on. The routed ones land as one undo step,
//! all or none; a dry run lands nothing and plans the same. The net's
//! connections are read from the computed connectivity (`fills_and_rats`):
//! a pour whose fill failed connects nothing and is named. See
//! `docs/CLI.md`, "Routing a whole net".

use std::path::Path;

use pcb_geom::{ConnectionCounts, FailedFill, NetUnrouted, PadName, RatLine, fills_and_rats};
use signex_drc::DrcRules;
use signex_engine::pcb::route::{LoopRemoval, RouteGloss, RouteMode};
use signex_engine::pcb::{BoardCommand, BoardEngine};
use signex_i18n::Translatable;
use signex_types::corner::CornerRule;
use signex_types::net_class::NetClass;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_layer::CopperLayer;

use super::route_order::{RouteMade, RouteOrder, gone, not_placed, plan_route};
use crate::app::Signex;
use crate::app::pcb_tools::BoardPlaceTool;

/// The tool a net order routes with, and whose name its undo step carries.
const TOOL: BoardPlaceTool = BoardPlaceTool::InteractiveRouting;

/// `route_net`'s order: the net, and the layer and width every connection
/// takes when given (else each its own, as Interactive Routing's order).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NetOrder {
    pub net: u32,
    pub layer: Option<CopperLayer>,
    pub width_mm: Option<f64>,
    pub dry_run: bool,
}

/// One unrouted connection of the net, as the ratsnest has it, and what
/// came of it: the route made, or why it was not made.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NetConnection {
    pub line: RatLine,
    pub pads: (PadName, PadName),
    pub outcome: Result<RouteMade, Translatable>,
}

/// The net's connections before and after the order: how many it needs
/// and how many of them are unrouted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NetCount {
    pub total: usize,
    pub unrouted: usize,
}

/// What a net order routed, or for a dry run would route.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NetRouted {
    /// Every connection that was unrouted, in the order it was tried.
    pub connections: Vec<NetConnection>,
    pub before: NetCount,
    pub after: NetCount,
    /// The net's pours whose fill failed, after the order: they connect
    /// nothing, so the counts may miss connections they would make.
    pub failed_pours: Vec<FailedFill>,
    /// The board revision after the step; before it, for a dry run or when
    /// nothing was to route.
    pub revision: u64,
}

impl NetRouted {
    /// How many connections were routed.
    pub(crate) fn routed(&self) -> usize {
        (self.connections.iter())
            .filter(|c| c.outcome.is_ok())
            .count()
    }
}

impl Signex {
    /// Route every unrouted connection of `order`'s net on the board at
    /// `path` as one undo step (none for a dry run). Refused, with nothing
    /// landed, when there were connections to route and none was routed:
    /// the reason is the first connection's.
    pub(crate) fn run_net_order(
        &mut self,
        path: &Path,
        order: &NetOrder,
    ) -> Result<NetRouted, Translatable> {
        run_net_order(self, path, order)
    }
}

fn run_net_order(
    app: &mut Signex,
    path: &Path,
    order: &NetOrder,
) -> Result<NetRouted, Translatable> {
    let (planned, commands) = {
        let board = app
            .document_state
            .pcb_board(path)
            .ok_or_else(|| gone(TOOL))?;
        let (rules, classes) = app.board_design_rules(path, board).map_err(|why| {
            Translatable::new(signex_i18n::ids::PCB_ROUTE_NO_RULES).arg("why", why)
        })?;
        plan_net(board, (&rules, classes.as_slice()), order)
    };
    let first_refusal = (planned.connections.iter())
        .find_map(|c| c.outcome.as_ref().err())
        .cloned();
    if let (0, Some(why)) = (planned.routed(), first_refusal) {
        return Err(why);
    }
    let revision = app.land_order(path, TOOL, commands, order.dry_run)?;
    Ok(NetRouted {
        revision,
        ..planned
    })
}

/// The plan of `order` on `board`: each connection tried on the board the
/// ones before it leave, and the commands that land the routed ones, in
/// that order.
fn plan_net(
    board: &PcbBoard,
    (rules, classes): (&DrcRules, &[NetClass]),
    order: &NetOrder,
) -> (NetRouted, Vec<BoardCommand>) {
    let found = fills_and_rats(board, None);
    let unrouted = (found.counts.per_net.get(&order.net)).map(NetUnrouted::shortest_first);
    let mut scratch = BoardEngine::new(board.clone(), 0);
    let mut commands = Vec::new();
    let mut connections = Vec::new();
    for (line, pads) in unrouted.unwrap_or_default() {
        let route = connection_order(order, line);
        let outcome = plan_route(scratch.board(), rules.clone(), classes.to_vec(), &route)
            .and_then(|planned| {
                scratch
                    .execute_batch(planned.commands.clone())
                    .map_err(|error| not_placed(TOOL, error.to_string()))?;
                commands.extend(planned.commands);
                Ok(planned.made)
            });
        connections.push(NetConnection {
            line,
            pads,
            outcome,
        });
    }
    let after = fills_and_rats(scratch.board(), Some((board, &found.fills)));
    let count = |counts: &ConnectionCounts| {
        let (total, unrouted) = counts.of_net(order.net);
        NetCount { total, unrouted }
    };
    let planned = NetRouted {
        connections,
        before: count(&found.counts),
        after: count(&after.counts),
        failed_pours: (after.counts.failed_pours.get(&order.net).cloned()).unwrap_or_default(),
        revision: 0,
    };
    (planned, commands)
}

/// Interactive Routing's order for one connection: from the pad at one end
/// of `line` to the pad at the other, on the net, with the board's own
/// corner rule and mode and no loop removal or gloss.
fn connection_order(order: &NetOrder, line: RatLine) -> RouteOrder {
    RouteOrder {
        tool: TOOL,
        points: vec![line.from.to_mm(), line.to.to_mm()],
        layer: order.layer,
        width_mm: order.width_mm,
        net: Some(order.net),
        nets: Vec::new(),
        corner: CornerRule::BOARD_ROUTING_DEFAULT,
        mode: RouteMode::default(),
        loops: LoopRemoval::default(),
        gloss: RouteGloss::default(),
        dry_run: true,
    }
}
