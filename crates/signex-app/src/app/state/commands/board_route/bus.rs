//! The planning of a pair or bus route (#2389): where each net starts, the
//! width and pitch of the tracks, and one more leg of the centre line with
//! every member's tracks along it.

use pcb_geom::{CopperItem, ItemRef, PointNm, Shape, layer_bit, nm_to_mm};
use signex_drc::DrcRules;
use signex_engine::pcb::draw::TrackStyle;
use signex_engine::pcb::route::{
    BusMember, BusStyle, RouteDraft, RouteRefusal, bus_draft, bus_leg_candidates, draft_fits,
    nearest_net_point, pair_width_gap,
};
use signex_types::corner::CornerRule;
use signex_types::net_class::{NetClass, first_matching_class};
use signex_types::pcb::{PcbBoard, Point, Via};
use signex_types::pcb_layer::CopperLayer;
use uuid::Uuid;

use super::{rule_via, rule_width, walk_rules};

/// The centre line `centre` with one more leg to `to`, bent by `corner`, and
/// every member's tracks along it with the start vias: the first of the
/// engine's candidate legs whose members keep the rules' clearance from the
/// board and from each other's start vias (#3495, Caner 2026-12-03: pairs
/// bend at the board's corner). The one planner of a click and of the
/// operand form, so the two route alike. Why none fits: the first
/// candidate's refusal.
pub(crate) fn fit_bus_leg(
    board: &PcbBoard,
    rules: &DrcRules,
    (members, style, start_vias): (&[BusMember], &BusStyle, &[Via]),
    centre: &[Point],
    (to, corner): (Point, CornerRule),
    mut ids: impl FnMut() -> Uuid,
) -> Result<(Vec<Point>, RouteDraft), RouteRefusal> {
    let anchor = *centre.last().ok_or(RouteRefusal::Blocked)?;
    let clearance = |a: &CopperItem, b: &CopperItem| rules.clearance_between(a, b);
    let route = walk_rules(board, &clearance, rules, corner);
    let candidates = bus_leg_candidates(board, members, anchor, to, style, &route)?;
    let mut first_refusal = None;
    for leg in candidates {
        let mut line = centre.to_vec();
        line.extend(leg);
        let checked = bus_draft(board, members, &line, style, &mut ids).and_then(|tracks| {
            let draft = RouteDraft {
                vias: start_vias.to_vec(),
                ..tracks
            };
            draft_fits(board, &draft, &clearance, rules.widest_clearance()).map(|()| draft)
        });
        match checked {
            Ok(draft) => return Ok((line, draft)),
            Err(refusal) => {
                first_refusal.get_or_insert(refusal);
            }
        }
    }
    Err(first_refusal.unwrap_or(RouteRefusal::Blocked))
}

/// Where each of `nets` starts a pair or bus route at `at` on `layer`: its
/// copper on `layer` nearest `at`, else its copper on another layer with a
/// via there (maintainer 2026-11-18), the via `via_at` makes with its net
/// and the rules' size. The one start planner of the click and the operand
/// form (#2988). `Err` is the net with no copper at all.
pub(crate) fn member_starts(
    board: &PcbBoard,
    rules: &DrcRules,
    (nets, layer): (&[u32], CopperLayer),
    at: Point,
    via_at: impl Fn(Point) -> Via,
) -> Result<(Vec<BusMember>, Vec<Via>), u32> {
    let mut members = Vec::with_capacity(nets.len());
    let mut start_vias = Vec::new();
    for &net in nets {
        let (anchor, off_layer) = match nearest_net_point(board, net, layer, at) {
            Some(anchor) => (Some(anchor), false),
            None => (nearest_on_any_layer(board, net, at), true),
        };
        let anchor = anchor.ok_or(net)?;
        if off_layer {
            let via = Via {
                attributes: Default::default(),
                net,
                ..via_at(anchor)
            };
            start_vias.push(rule_via(via, rules));
        }
        members.push(BusMember { net, anchor });
    }
    Ok((members, start_vias))
}

/// `net`'s copper nearest `at` on the topmost copper layer that has any.
fn nearest_on_any_layer(board: &PcbBoard, net: u32, at: Point) -> Option<Point> {
    CopperLayer::all().find_map(|layer| nearest_net_point(board, net, layer, at))
}

/// The name of `net` on `board`, else its number.
pub(crate) fn net_name(board: &PcbBoard, net: u32) -> String {
    board
        .nets
        .iter()
        .find(|n| n.number == net)
        .map_or_else(|| net.to_string(), |n| n.name.clone())
}

/// What a pair or bus is routed with besides the board and its rules.
pub(crate) struct BusAsk<'a> {
    /// A pair takes its net class's coupled width and gap.
    pub(crate) is_pair: bool,
    pub(crate) nets: &'a [u32],
    pub(crate) layer: CopperLayer,
    /// The width the tool's form or the board gives a track.
    pub(crate) width_mm: f64,
    /// The width set for this route alone (#3497), held within the written
    /// rules.
    pub(crate) route_width_mm: Option<f64>,
    /// The gap set for this route alone (#3497), never under the clearance.
    pub(crate) route_gap_mm: Option<f64>,
}

/// The width and pitch of the tracks of `ask.nets` on its layer: the first
/// net's route width (its class, within the rules), and for a pair its
/// class's coupled width and gap. The gap is never under the clearance the
/// rules ask between any two of the nets.
pub(crate) fn bus_style(
    board: &PcbBoard,
    classes: &[NetClass],
    rules: &DrcRules,
    ask: &BusAsk,
) -> BusStyle {
    let BusAsk {
        is_pair,
        nets,
        layer,
        width_mm,
        route_width_mm,
        route_gap_mm,
    } = *ask;
    let style = TrackStyle {
        layer,
        width_mm,
        net: nets[0],
        end_cap: Default::default(),
    };
    let width = rule_width(board, classes, rules, &style);
    let layers = 1 << layer_bit(layer);
    let probe = |net| CopperItem {
        item: ItemRef::Track(Uuid::nil()),
        net,
        layers,
        shape: Shape::Capsule {
            a: PointNm::ORIGIN,
            b: PointNm::ORIGIN,
            radius: 0,
        },
        pad_center: None,
    };
    let least_gap = nets
        .iter()
        .flat_map(|&a| nets.iter().map(move |&b| (a, b)))
        .filter(|(a, b)| a != b)
        .map(|(a, b)| rules.clearance_between(&probe(a), &probe(b)))
        .max()
        .map_or(0.0, nm_to_mm);
    let (width, gap) = if is_pair {
        let class = first_matching_class(classes, &net_name(board, nets[0]));
        pair_width_gap(class, width, least_gap, least_gap)
    } else {
        (width, least_gap)
    };
    let width = route_width_mm.map_or(width, |w| {
        let asked = TrackStyle {
            width_mm: w,
            ..style
        };
        rule_width(board, &[], rules, &asked)
    });
    let gap = route_gap_mm.map_or(gap, |g| g.max(least_gap));
    BusStyle {
        layer,
        width_mm: width,
        pitch_mm: width + gap,
    }
}
