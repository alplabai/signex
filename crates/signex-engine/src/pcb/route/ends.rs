//! What a route's ends land on (#2389): the copper a route starts from on
//! any copper layer, the pad a leg ends on, and the via that joins a leg to
//! a pad off its layer. The rules they serve: `docs/PCB_TOOLS.md`,
//! "Interactive Routing".

use pcb_geom::route::{NewCopper, NewKind, RouteWorld};
use pcb_geom::{
    PointNm, collect_copper, layer_bit, layer_mask, pad_layers, pad_pieces, pieces_on, via_layers,
    via_pieces, via_shape,
};
use signex_types::pcb::{PadNet, PcbBoard, Point, Via};
use signex_types::pcb_free::free_pad_frame;
use signex_types::pcb_layer::CopperLayer;
use uuid::Uuid;

use super::{RouteDraft, RouteRefusal, RouteRules};
use crate::pcb::draw::TrackStyle;
use crate::pcb::{BoardCommand, FootprintPad};

/// A pad a route's point lands on: its footprint and pad ids, the
/// footprint's reference, the pad's number, its net (0 for none) and the
/// copper layers it reaches (a `layer_bit` mask).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PadAt {
    pub footprint: Uuid,
    pub pad: Uuid,
    pub reference: String,
    pub number: String,
    pub net: u32,
    pub layers: u32,
}

impl PadAt {
    /// The pad as a person names it, `U1.3`.
    pub fn label(&self) -> String {
        match (self.reference.is_empty(), self.number.is_empty()) {
            (false, _) => format!("{}.{}", self.reference, self.number),
            // A free pad belongs to no part.
            (true, false) => self.number.clone(),
            (true, true) => "free pad".to_string(),
        }
    }
}

/// What a leg of a route on `route_net` does at the pad it ends on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PadEnd {
    /// No pad there, or one of the route's net (or a route of no net yet).
    Free,
    /// A pad of no net: it joins the route's net with the route, as a
    /// connection made on the board (maintainer 2026-11-18).
    Joins { pad: PadAt, route_net: u32 },
    /// A pad of another net: the leg is refused.
    OtherNet { pad: PadAt, route_net: u32 },
}

/// The topmost copper layer holding netted copper under `at`, and its net:
/// where a route started there begins when the active layer has none (a
/// surface pad on another layer), so its first leg starts with a via.
pub fn copper_under(board: &PcbBoard, at: Point) -> Option<(CopperLayer, u32)> {
    copper_under_where(board, at, |net| net != 0)
}

/// The topmost copper layer holding copper of a net `wanted` takes under
/// `at`, and that net.
fn copper_under_where(
    board: &PcbBoard,
    at: Point,
    wanted: impl Fn(u32) -> bool,
) -> Option<(CopperLayer, u32)> {
    let p = PointNm::from_mm(at, "route start").ok()?;
    let copper = collect_copper(board);
    CopperLayer::all().find_map(|layer| {
        let bit = 1 << layer_bit(layer);
        copper
            .iter()
            .find(|item| wanted(item.net) && item.layers & bit != 0 && item.shape.contains(p, 0))
            .map(|item| (layer, item.net))
    })
}

/// Whether copper of `net` lies under `at` on `layer`.
fn has_copper_of(board: &PcbBoard, at: Point, net: u32, layer: CopperLayer) -> bool {
    let Ok(p) = PointNm::from_mm(at, "route start") else {
        return false;
    };
    let bit = 1 << layer_bit(layer);
    (collect_copper(board).iter())
        .any(|item| item.net == net && item.layers & bit != 0 && item.shape.contains(p, 0))
}

/// Whether `board` holds copper of any net on any layer: a pad, a track, a
/// via or a pour a route could start from (#3848).
pub fn has_netted_copper(board: &PcbBoard) -> bool {
    collect_copper(board).iter().any(|item| item.net != 0)
}

/// `style`, started at `at`: with no copper of its net on its layer there,
/// it starts on the layer of the copper under `at` on another copper layer
/// (a surface pad off the active layer), so the first leg adds a via there
/// and runs on the active layer (maintainer 2026-11-18). A route of a net
/// (given by the caller or taken from the active layer) looks for copper of
/// that net and keeps it (#4240); a route of no net, unless the caller set
/// it so (`net_set`, the tool's form or `net=`), takes the net of the
/// netted copper it starts on. Over bare board it stays as it is.
pub fn start_on_copper(
    board: &PcbBoard,
    at: Point,
    style: TrackStyle,
    net_set: bool,
) -> TrackStyle {
    if style.net != 0 {
        if has_copper_of(board, at, style.net, style.layer) {
            return style;
        }
        return match copper_under_where(board, at, |net| net == style.net) {
            Some((layer, _)) => TrackStyle { layer, ..style },
            None => style,
        };
    }
    if net_set {
        return style;
    }
    match copper_under(board, at) {
        Some((layer, net)) => TrackStyle {
            layer,
            net,
            ..style
        },
        None => style,
    }
}

/// The via at `to` when a leg of `style` ends on a pad off its layer (a
/// surface pad on Top while the leg runs on an inner layer, or a point
/// outside a through pad's smaller copper on the leg's layer). A leg of no
/// net yet takes the lowest net among the pads the via reaches, so the
/// result does not depend on their order; [`pad_end`] then refuses it if
/// they differ. `new_via` makes the via at `to` (the caller sizes it and
/// gives it its id). None either where a via of the leg's net already
/// joins its layer to the pad at `to` (#4240): the leg ends on that via.
pub fn end_via(
    board: &PcbBoard,
    to: Point,
    style: &mut TrackStyle,
    new_via: impl FnOnce(Point) -> Via,
) -> Option<Via> {
    if pads_at(board, to, u32::MAX).is_empty()
        || !pads_at(board, to, 1 << layer_bit(style.layer)).is_empty()
        || via_of_net_at(board, to, style.net, style.layer)
    {
        return None;
    }
    let via = new_via(to);
    if style.net == 0 {
        let reached = pads_at(board, to, via_layers(&via));
        let nets = reached.iter().map(|pad| pad.net).filter(|net| *net != 0);
        style.net = nets.min().unwrap_or(0);
    }
    Some(Via {
        attributes: Default::default(),
        net: style.net,
        ..via
    })
}

/// Whether a via of `net` (not 0) joins `layer` to a pad at `at`: its
/// copper on `layer` (per-layer sizes and removed rings read, as a pad's
/// are) lies under `at`, and its span reaches the copper of a pad there. A
/// via of another net, one that stops short of `layer`, or one that does
/// not reach the pad does not count.
fn via_of_net_at(board: &PcbBoard, at: Point, net: u32, layer: CopperLayer) -> bool {
    let Ok(p) = PointNm::from_mm(at, "route point") else {
        return false;
    };
    let bit = 1 << layer_bit(layer);
    net != 0
        && board.vias.iter().any(|via| {
            via.net == net
                && via_pieces(via)
                    .is_ok_and(|pieces| pieces_on(pieces, bit).any(|shape| shape.contains(p, 0)))
                && !pads_at(board, at, via_layers(via)).is_empty()
        })
}

/// Every pad under `at` on a copper layer of `layers` (a `layer_bit` mask),
/// by pad id, so no answer depends on board order. A part's pad counts
/// netted or not; a free pad only with a net, as one of no net cannot join
/// a route.
fn pads_at(board: &PcbBoard, at: Point, layers: u32) -> Vec<PadAt> {
    let Ok(p) = PointNm::from_mm(at, "route point") else {
        return Vec::new();
    };
    let frame = free_pad_frame();
    let placed = board
        .footprints
        .iter()
        .flat_map(|footprint| footprint.pads.iter().map(move |pad| (footprint, pad)));
    let free = board
        .free
        .pads
        .iter()
        .filter(|pad| pad.net.as_ref().is_some_and(|net| net.number != 0))
        .map(|pad| (&frame, pad));
    let mut hits: Vec<PadAt> = placed
        .chain(free)
        .filter(|(footprint, pad)| {
            pad_pieces(footprint, pad)
                .is_ok_and(|pieces| pieces_on(pieces, layers).any(|shape| shape.contains(p, 0)))
        })
        .map(|(footprint, pad)| PadAt {
            footprint: footprint.uuid,
            pad: pad.uuid,
            reference: footprint.reference.clone(),
            number: pad.number.clone(),
            net: pad.net.as_ref().map_or(0, |net| net.number),
            layers: pad_layers(footprint, pad),
        })
        .collect();
    hits.sort_by_key(|hit| hit.pad);
    hits
}

/// Whether `at` is on a pad of `net` (not 0), on any copper layer: where
/// Automatically terminate routing ends a route (#3497).
pub fn lands_on_pad_of(board: &PcbBoard, at: Point, net: u32) -> bool {
    net != 0
        && pads_at(board, at, u32::MAX)
            .iter()
            .any(|pad| pad.net == net)
}

/// Every pad `draft`'s copper lands on (#4106): an end of one of its tracks
/// on the track's layer, or one of its vias on the via's span. Pads of the
/// route's net count as well as pads of no net it joins. Each pad once,
/// by label then pad id, so no answer depends on board order.
pub fn pads_touched(board: &PcbBoard, draft: &RouteDraft) -> Vec<PadAt> {
    let track_ends = draft.tracks.iter().flat_map(|track| {
        let layers = layer_mask(std::iter::once(track.layer.as_str()));
        [(track.start, layers), (track.end, layers)]
    });
    let vias = draft.vias.iter().map(|via| (via.position, via_layers(via)));
    let mut touched: Vec<PadAt> = Vec::new();
    for (at, layers) in track_ends.chain(vias).filter(|(_, layers)| *layers != 0) {
        for pad in pads_at(board, at, layers) {
            if !touched.iter().any(|seen| seen.pad == pad.pad) {
                touched.push(pad);
            }
        }
    }
    touched.sort_by(|a, b| a.label().cmp(&b.label()).then(a.pad.cmp(&b.pad)));
    touched
}

/// Whether a leg from `from` to `at` reaches a pad of `net`: `at` is on a
/// pad of `net` that `from` is not on. A leg that leaves a pad and ends on
/// that same pad (a click snapped to its edge) reaches none, so
/// Automatically terminate routing does not end the route there (#3497).
pub fn reaches_pad_of(board: &PcbBoard, from: Point, at: Point, net: u32) -> bool {
    if net == 0 {
        return false;
    }
    let left = pads_at(board, from, u32::MAX);
    pads_at(board, at, u32::MAX)
        .iter()
        .filter(|pad| pad.net == net)
        .any(|pad| {
            !left
                .iter()
                .any(|start| start.pad == pad.pad && start.footprint == pad.footprint)
        })
}

/// What a leg of `style` ending at `to` does at the pads there: those on
/// its layer, or with an end `via` those on the via's span. Any pad of
/// another net refuses it. A route of no net yet ends anywhere (it takes
/// the net of what it lands on).
pub fn pad_end(board: &PcbBoard, to: Point, style: &TrackStyle, via: Option<&Via>) -> PadEnd {
    let layers = via.map_or(1 << layer_bit(style.layer), via_layers);
    pad_end_on(board, to, style.net, layers)
}

/// What a layer-change `via` of a route on `net` does at the pads on its
/// span, by the rule of [`pad_end`].
pub fn via_pad_end(board: &PcbBoard, via: &Via, net: u32) -> PadEnd {
    pad_end_on(board, via.position, net, via_layers(via))
}

fn pad_end_on(board: &PcbBoard, at: Point, net: u32, layers: u32) -> PadEnd {
    if net == 0 {
        return PadEnd::Free;
    }
    let pads = pads_at(board, at, layers);
    let route_net = net;
    let foreign = pads
        .iter()
        .filter(|pad| pad.net != 0 && pad.net != net)
        .min_by_key(|pad| (pad.net, pad.pad));
    if let Some(pad) = foreign {
        let pad = pad.clone();
        return PadEnd::OtherNet { pad, route_net };
    }
    match pads.into_iter().find(|pad| pad.net == 0) {
        Some(pad) => PadEnd::Joins { pad, route_net },
        None => PadEnd::Free,
    }
}

/// The net a route of `net` has in the routing world: its own, or for a
/// route of no net a number no board uses (#3848). Copper of no net is an
/// obstacle to other copper (#2515), but not to the no-net route that starts
/// or ends on it, which joins it under this number in the routing world
/// only; the tracks keep no net.
pub(super) fn world_net(net: u32) -> u32 {
    if net == 0 { NO_NET_ROUTE } else { net }
}

/// The routing world's net of a route of no net ([`world_net`]).
const NO_NET_ROUTE: u32 = u32::MAX;

/// `board` with `draft`'s tracks and vias of no net on [`NO_NET_ROUTE`],
/// for the routing world only.
pub(super) fn with_route_net(mut board: PcbBoard, draft: &RouteDraft) -> PcbBoard {
    let ours = |uuid: &Uuid| {
        draft.tracks.iter().any(|t| t.uuid == *uuid) || draft.vias.iter().any(|v| v.uuid == *uuid)
    };
    for segment in board
        .segments
        .iter_mut()
        .filter(|s| s.net == 0 && ours(&s.uuid))
    {
        segment.net = NO_NET_ROUTE;
    }
    for via in board
        .vias
        .iter_mut()
        .filter(|v| v.net == 0 && ours(&v.uuid))
    {
        via.net = NO_NET_ROUTE;
    }
    board
}

/// `board` with each pad of no net under an end `(at, net)` of a route of
/// a net given that net, as joining it will (#2515: copper of no net is an
/// obstacle, but not the pad the route joins). Only the routing world sees
/// it; the join itself is [`join_pads`].
pub(super) fn with_joined_ends(
    mut board: PcbBoard,
    ends: impl IntoIterator<Item = (Point, u32)>,
) -> PcbBoard {
    for (at, net) in ends {
        if net == 0 {
            continue;
        }
        let joining: Vec<PadAt> = pads_at(&board, at, u32::MAX)
            .into_iter()
            .filter(|pad| pad.net == 0)
            .collect();
        let name = board
            .nets
            .iter()
            .find(|n| n.number == net)
            .map_or_else(String::new, |n| n.name.clone());
        for hit in joining {
            let pad = board
                .footprints
                .iter_mut()
                .filter(|f| f.uuid == hit.footprint)
                .flat_map(|f| f.pads.iter_mut())
                .find(|p| p.uuid == hit.pad);
            if let Some(pad) = pad {
                pad.net = Some(PadNet {
                    number: net,
                    name: name.clone(),
                });
            }
        }
    }
    board
}

/// Whether `via` keeps the rules' clearance on `board` with `draft` on it,
/// and stays out of keepouts that forbid vias.
pub fn via_fits(
    board: &PcbBoard,
    draft: &RouteDraft,
    via: &Via,
    rules: &RouteRules,
) -> Result<(), RouteRefusal> {
    let working = with_route_net(draft.applied_to(board), draft);
    let world = RouteWorld::with_reach(&working, rules.clearance, rules.reach);
    let shape = via_shape(via).map_err(|_| RouteRefusal::Unrepresentable)?;
    let new = NewCopper {
        kind: NewKind::Via,
        net: world_net(via.net),
        layers: via_layers(via),
        shape,
    };
    if world.is_clear(&new) {
        Ok(())
    } else {
        Err(RouteRefusal::ViaBlocked)
    }
}

/// The command that gives each `(footprint, pad, net)` of `joined` its net
/// on `board`, as a connection made on the board: the net is locked, so
/// Update PCB keeps it and lists it (`PadNetIssue::PadNetLocked`). `None`
/// when there is nothing to join, a pad is gone or a net is not in the
/// table.
pub fn join_pads(board: &PcbBoard, joined: &[(Uuid, Uuid, u32)]) -> Option<BoardCommand> {
    if joined.is_empty() {
        return None;
    }
    let mut pads = Vec::with_capacity(joined.len());
    for &(footprint, pad, net) in joined {
        let on = board.footprints.iter().find(|f| f.uuid == footprint)?;
        let mut pad = on.pads.iter().find(|p| p.uuid == pad)?.clone();
        let name = board.nets.iter().find(|n| n.number == net)?.name.clone();
        pad.net = Some(PadNet { number: net, name });
        pad.net_locked = true;
        pads.push(FootprintPad { footprint, pad });
    }
    Some(BoardCommand::ReplacePads { pads })
}
