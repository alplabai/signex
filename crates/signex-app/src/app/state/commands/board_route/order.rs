//! A route asked for in full (#2470), planned: what a routing tool runs from
//! its operands instead of clicks, by the same helpers and engine calls as
//! the clicks, from the board's own defaults and rules rather than the
//! person's tool form, corner rule and route mode (docs/DECISIONS.md,
//! 2026-11-24). A pair or Multi-Route is planned in `pair_order`.

use std::collections::BTreeMap;

use signex_drc::DrcRules;
use signex_engine::pcb::draw::{self, TrackStyle};
use signex_engine::pcb::route::{
    GlossSkip, LegRequest, LoopRemoval, PadAt, PadEnd, RouteDraft, RouteGloss, RouteMode,
    RoutedLeg, SEARCH_BUDGET, copper_under, end_via, gloss_skip, join_pads, pad_end,
    start_on_copper, via_pad_end,
};
use signex_engine::pcb::{BoardCommand, BoardItemId};
use signex_i18n_ids::{Translatable, ids};
use signex_types::corner::{CornerMode, CornerRule};
use signex_types::net_class::NetClass;
use signex_types::pcb::{PcbBoard, Point, Via};
use signex_types::pcb_layer::CopperLayer;
use uuid::Uuid;

use super::bus::net_name;
use super::gloss::{GlossInputs, checked_route_gloss, first_and_last, moved_by_gloss};
use super::operands::tool_refusal;
use super::pair_order::plan_bus;
use super::route_tool::RouteTool;
use super::{refusal_line, route_commands, route_on, rule_via, rule_width, with_end_via};

/// Gives each new object its id: the call's id source.
pub(crate) type NewId<'a> = &'a dyn Fn() -> Uuid;

/// A route of one net, a pair or several nets, named in full.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RouteOrder {
    pub(crate) tool: RouteTool,
    /// Board points in model mm: the start, the corners, the end.
    pub(crate) points: Vec<Point>,
    pub(crate) layer: Option<CopperLayer>,
    pub(crate) width_mm: Option<f64>,
    /// The route's net, or either net of a pair.
    pub(crate) net: Option<u32>,
    /// A Multi-Route's nets.
    pub(crate) nets: Vec<u32>,
    pub(crate) corner: CornerRule,
    pub(crate) mode: RouteMode,
    /// What the route takes off when it lands (#3498): only what the
    /// order's own operands ask, never the person's switches.
    pub(crate) loops: LoopRemoval,
    /// How the route and the tracks it pushes are glossed (#3498): only
    /// the order's own operands, off unless given.
    pub(crate) gloss: RouteGloss,
    pub(crate) dry_run: bool,
}

/// What an order made, or for a dry run would make.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RouteMade {
    pub(crate) draft: RouteDraft,
    /// Pads of no net the route ended on, each with the net it joins.
    pub(crate) joined: Vec<(PadAt, u32)>,
    pub(crate) layer: CopperLayer,
    pub(crate) width_mm: f64,
    pub(crate) nets: Vec<u32>,
}

/// An order planned on a board, not landed yet: the route made, the
/// commands that land it, the items of the old runs they take off, the
/// tracks gloss moved (#3498) and why a gloss asked for did not run at all
/// (#3547).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PlannedRoute {
    pub(crate) made: RouteMade,
    pub(crate) commands: Vec<BoardCommand>,
    pub(crate) removed: Vec<BoardItemId>,
    pub(crate) glossed: Vec<Uuid>,
    pub(crate) gloss_skipped: Option<GlossSkip>,
}

/// Plan `order` on `board` with the board's `rules` and net `classes`: the
/// route, glossed and with its loops taken off as the order's own operands
/// ask, and the commands that land it.
pub(crate) fn plan_route(
    board: &PcbBoard,
    (rules, classes): (&DrcRules, &[NetClass]),
    order: &RouteOrder,
    new_id: NewId,
) -> Result<PlannedRoute, Translatable> {
    let tool = order.tool;
    let mut made = match tool {
        RouteTool::DiffPair | RouteTool::MultiRoute => {
            plan_bus(board, rules, classes, order, new_id)?
        }
        _ => plan_single(board, rules, classes, order, new_id)?,
    };
    // Glossed and checked here, with no drawn copy (#3498, B).
    let laid: BTreeMap<Uuid, CornerMode> = (made.draft.tracks.iter())
        .map(|t| (t.uuid, order.corner.mode))
        .collect();
    let inputs = GlossInputs {
        board,
        rules,
        classes,
        efforts: if tool.glosses() {
            order.gloss
        } else {
            RouteGloss::default()
        },
        frozen: order.corner.mode,
        laid: &laid,
        pinned: first_and_last(&order.points),
    };
    let gloss_skipped = gloss_skip(board, &made.draft, inputs.efforts, classes);
    let glossed = match checked_route_gloss(&inputs, &made.draft) {
        Some(landing) => {
            let moved = moved_by_gloss(&made.draft, &landing);
            made.draft = landing;
            moved
        }
        None => Vec::new(),
    };
    let loops = if tool.removes_loops() {
        order.loops
    } else {
        LoopRemoval::default()
    };
    let (commands, removed) = landing_commands(board, rules, &made, loops, tool)?;
    Ok(PlannedRoute {
        made,
        commands,
        removed,
        glossed,
        gloss_skipped,
    })
}

/// The commands that land `made` on `board`, with the old runs `loops`
/// takes off, and the pads of no net it ends on joined to its net; the
/// items of those runs. Refused when such a pad is gone.
pub(crate) fn landing_commands(
    board: &PcbBoard,
    rules: &DrcRules,
    made: &RouteMade,
    loops: LoopRemoval,
    tool: RouteTool,
) -> Result<(Vec<BoardCommand>, Vec<BoardItemId>), Translatable> {
    // The island check reads pours as the board shows them (#4382).
    let gaps = rules.pour_edge_gaps(board);
    let (mut commands, removed) = route_commands(board, &made.draft, &made.nets, loops, &gaps);
    let joins: Vec<(Uuid, Uuid, u32)> = (made.joined.iter())
        .map(|(pad, net)| (pad.footprint, pad.pad, *net))
        .collect();
    if !joins.is_empty() {
        let join = join_pads(board, &joins).ok_or_else(|| {
            tool_refusal(tool.name(), Translatable::new(ids::PCB_ROUTE_JOIN_GONE))
        })?;
        commands.push(join);
    }
    Ok((commands, removed))
}

/// The copper layer an order routes on: the one it names, else the layer
/// of the netted copper under its start.
pub(super) fn order_layer(
    board: &PcbBoard,
    order: &RouteOrder,
    start: Point,
) -> Result<CopperLayer, Translatable> {
    if let Some(layer) = order.layer {
        return Ok(layer);
    }
    copper_under(board, start)
        .map(|(layer, _)| layer)
        .ok_or_else(|| {
            let why = Translatable::new(ids::PCB_ROUTE_ORDER_NO_LAYER);
            tool_refusal(order.tool.name(), why)
        })
}

/// The refusal of a leg aimed at `pad` of another net than `route_net`.
fn other_net(tool: RouteTool, board: &PcbBoard, pad: &PadAt, route_net: u32) -> Translatable {
    let why = Translatable::new(ids::PCB_ROUTE_END_OTHER_NET)
        .arg("pad", pad.label())
        .arg("pad_net", net_name(board, pad.net))
        .arg("net", net_name(board, route_net));
    tool_refusal(tool.name(), why)
}

/// A one-net route: Track, Quick Route or Interactive Routing. The start
/// takes the click's style (`route::start_on_copper`, the width by the
/// tool's rule), each later point one leg as that tool's click adds it.
fn plan_single(
    board: &PcbBoard,
    rules: &DrcRules,
    classes: &[NetClass],
    order: &RouteOrder,
    new_id: NewId,
) -> Result<RouteMade, Translatable> {
    let tool = order.tool;
    let Some((&start, rest)) = order.points.split_first() else {
        return Err(tool_refusal(
            tool.name(),
            Translatable::new(ids::PCB_ROUTE_ORDER_POINTS),
        ));
    };
    let layer = order_layer(board, order, start)?;
    let net_set = order.net.is_some();
    let mut style = TrackStyle::starting_at(board, start, layer);
    if let Some(net) = order.net {
        style.net = net;
    }
    if let Some(width) = order.width_mm {
        style.width_mm = width;
    }
    let mut style = start_on_copper(board, start, style, net_set);
    // A width given replaces the net class's, as the form's does (#2400).
    let classes: &[NetClass] = if order.width_mm.is_some() {
        &[]
    } else {
        classes
    };
    style = match tool {
        RouteTool::Track => style.with_class_width(board, classes),
        _ => TrackStyle {
            width_mm: rule_width(board, classes, rules, &style),
            ..style
        },
    };
    // Copper under the start off the route's layer: the first leg starts
    // with a via there (`route::next_leg_style`).
    let mut start_via = (style.layer != layer).then(|| Via {
        attributes: Default::default(),
        net: style.net,
        ..draw::new_via(board, new_id(), start)
    });
    if tool != RouteTool::Track {
        start_via = start_via.map(|via| rule_via(via, rules));
    }
    style.layer = layer;
    let mut draft = RouteDraft::default();
    let mut joined = Vec::new();
    let mut anchor = start;
    for &to in rest {
        if style.net == 0 && !net_set {
            style.net = draw::net_under(board, to, 1 << pcb_geom::layer_bit(layer));
            style = style.with_class_width(board, classes);
        }
        let via = start_via.take();
        let leg = (anchor, to);
        let legs = match tool {
            RouteTool::Track => track_leg(board, leg, &mut style, via, order, new_id)?,
            RouteTool::QuickRoute => vec![RoutedLeg {
                tracks: draw::track_run(anchor, to, order.corner, style, new_id),
                via,
                ..RoutedLeg::default()
            }],
            _ => {
                let so_far = (&draft, rules);
                let (legs, pad) = router_leg(board, so_far, leg, &mut style, via, order, new_id)?;
                joined.extend(pad.map(|pad| (pad, style.net)));
                legs
            }
        };
        for leg in legs {
            draft.add(leg);
        }
        anchor = to;
    }
    Ok(RouteMade {
        draft,
        joined,
        layer,
        width_mm: style.width_mm,
        nets: vec![style.net],
    })
}

/// One Track leg: straight legs bent by the corner rule, a via at its end
/// for a pad off its layer; refused at a pad of another net
/// (`route::route_clicked`).
fn track_leg(
    board: &PcbBoard,
    (anchor, to): (Point, Point),
    style: &mut TrackStyle,
    start: Option<Via>,
    order: &RouteOrder,
    new_id: NewId,
) -> Result<Vec<RoutedLeg>, Translatable> {
    let end = end_via(board, to, style, |at| draw::new_via(board, new_id(), at));
    if let Some(refusal) = start_conflict(board, start.as_ref(), style.net, order.tool) {
        return Err(refusal);
    }
    if let PadEnd::OtherNet { pad, route_net } = pad_end(board, to, style, end.as_ref()) {
        return Err(other_net(order.tool, board, &pad, route_net));
    }
    let tracks = draw::track_run(anchor, to, order.corner, *style, new_id);
    if tracks.is_empty() && start.is_none() {
        return Ok(Vec::new());
    }
    let run = RoutedLeg {
        tracks,
        via: start,
        ..RoutedLeg::default()
    };
    let end = RoutedLeg {
        via: end,
        ..RoutedLeg::default()
    };
    Ok(vec![run, end])
}

/// One Interactive Routing leg, routed against the route so far, `draft`,
/// and the pad of no net it joins (`router::router_clicked`,
/// `route_end::leg_end`).
fn router_leg(
    board: &PcbBoard,
    (draft, rules): (&RouteDraft, &DrcRules),
    (anchor, to): (Point, Point),
    style: &mut TrackStyle,
    start: Option<Via>,
    order: &RouteOrder,
    new_id: NewId,
) -> Result<(Vec<RoutedLeg>, Option<PadAt>), Translatable> {
    let tool = order.tool;
    let new_via = |at| draw::new_via(board, new_id(), at);
    let end = end_via(board, to, style, new_via).map(|via| rule_via(via, rules));
    if let Some(refusal) = start_conflict(board, start.as_ref(), style.net, tool) {
        return Err(refusal);
    }
    let joins = match pad_end(board, to, style, end.as_ref()) {
        PadEnd::Free => None,
        PadEnd::Joins { pad, .. } => Some(pad),
        PadEnd::OtherNet { pad, route_net } => return Err(other_net(tool, board, &pad, route_net)),
    };
    let leg = LegRequest {
        from: anchor,
        to,
        style: *style,
        via: start,
    };
    let modes = (order.corner, order.mode, SEARCH_BUDGET);
    let legs = route_on(board, draft, rules, leg, modes, new_id)
        .and_then(|leg| with_end_via(board, draft, rules, leg, end, order.corner))
        .map_err(|refusal| Translatable::new(refusal_line(refusal)))?;
    Ok((legs, joins))
}

/// The refusal of a layer-change via at a route's start that would reach a
/// pad of another net.
fn start_conflict(
    board: &PcbBoard,
    via: Option<&Via>,
    net: u32,
    tool: RouteTool,
) -> Option<Translatable> {
    match via_pad_end(board, via?, net) {
        PadEnd::OtherNet { pad, route_net } => Some(other_net(tool, board, &pad, route_net)),
        PadEnd::Free | PadEnd::Joins { .. } => None,
    }
}
