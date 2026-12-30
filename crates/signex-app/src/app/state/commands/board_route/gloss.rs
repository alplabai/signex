//! Gloss while routing (#3498), planned: a route's draft glossed and checked
//! in full, and what the gloss moved. When a route glosses, and what a click
//! keeps of it, is the routing tools' (`handlers/pcb_tool/route_gloss.rs`).

use std::collections::{BTreeMap, BTreeSet};

use pcb_geom::CopperItem;
use signex_drc::DrcRules;
use signex_engine::pcb::route::{GlossAsk, RouteDraft, RouteGloss, checked_gloss_keeping_edges};
use signex_types::corner::CornerMode;
use signex_types::net_class::NetClass;
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

/// What a gloss reads besides the draft.
pub(crate) struct GlossInputs<'a> {
    pub(crate) board: &'a PcbBoard,
    pub(crate) rules: &'a DrcRules,
    pub(crate) classes: &'a [NetClass],
    pub(crate) efforts: RouteGloss,
    pub(crate) frozen: CornerMode,
    pub(crate) laid: &'a BTreeMap<Uuid, CornerMode>,
    pub(crate) pinned: Vec<Point>,
}

/// `draft` glossed and checked in full on `inputs.board`; `None` when it
/// cannot be, so the unglossed draft lands. The pair and length-group
/// limits (Decisions 4, 9) are the engine's (`gloss_limits`).
pub(crate) fn checked_route_gloss(inputs: &GlossInputs, draft: &RouteDraft) -> Option<RouteDraft> {
    let efforts = inputs.efforts;
    if efforts.is_off() {
        return None;
    }
    let rules = inputs.rules;
    let clearance = |a: &CopperItem, b: &CopperItem| rules.clearance_between(a, b);
    let gap = |a: u32, b: u32| rules.net_pair_clearance(a, b);
    // Each track's own edge clearance, as the design rule check measures it.
    let edge = |net: u32, layers: u32| rules.edge_clearance(net, layers);
    let excluded = BTreeSet::new();
    let ask = GlossAsk {
        efforts,
        frozen: inputs.frozen,
        laid: inputs.laid,
        pinned: inputs.pinned.clone(),
        net_gap: &gap,
        edge: &edge,
        widest_edge: rules.widest_edge_clearance(),
        classes: inputs.classes,
        excluded: &excluded,
    };
    // The island check reads pours as the board shows them (#4382).
    let gaps = rules.pour_edge_gaps(inputs.board);
    checked_gloss_keeping_edges(
        inputs.board,
        draft,
        &ask,
        &clearance,
        rules.widest_clearance(),
        &gaps,
    )
}

/// The tracks `landing` (a glossed copy of `draft`) moved: the route's
/// and the pushed tracks it lands at a new place.
pub(crate) fn moved_by_gloss(draft: &RouteDraft, landing: &RouteDraft) -> Vec<Uuid> {
    let was = |t: &signex_types::pcb::Segment| {
        draft.tracks.iter().chain(&draft.shoved).any(|old| old == t)
    };
    (landing.tracks.iter().chain(&landing.shoved))
        .filter(|t| !was(t))
        .map(|t| t.uuid)
        .collect()
}

/// A route's first and last point: its start and current end.
pub(crate) fn first_and_last(points: &[Point]) -> Vec<Point> {
    points
        .first()
        .into_iter()
        .chain(points.last())
        .copied()
        .collect()
}

/// The points a click route's gloss never cuts at: its first and current
/// point and the pads it joins.
pub(crate) fn click_pins(
    board: &PcbBoard,
    points: &[Point],
    joined: &[(Uuid, Uuid, u32)],
) -> Vec<Point> {
    let mut pins = first_and_last(points);
    for &(footprint, pad, _) in joined {
        let at = (board.footprints.iter())
            .filter(|f| f.uuid == footprint)
            .flat_map(|f| f.pads.iter().filter(|p| p.uuid == pad).map(move |p| (f, p)))
            .find_map(|(f, p)| pcb_geom::pad_world_center(f, p).ok());
        pins.extend(at.map(|nm| nm.to_mm()));
    }
    pins
}
