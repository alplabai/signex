//! Several nets routed side by side (#2389): a differential pair, or a bus
//! of selected nets (Multi-Route). The route is one centre line; each
//! member follows it at its offset (`pcb_geom::route::parallel_paths`),
//! leftmost member on the left, joined straight to its own start point.
//! The centre line walks around other nets' copper as wide as the whole
//! bus, its own members' copper no obstacle (`RouteWorld::with_kin`); the
//! member tracks are then checked one by one, gaps between members
//! included, by [`super::draft_fits`].

use pcb_geom::route::{RouteWorld, Walk, bus_offsets, parallel_paths, walkaround};
use pcb_geom::{PointNm, Shape, collect_copper, layer_bit, mm_to_nm};
use signex_types::format::pcb_layer_token;
use signex_types::pcb::{PcbBoard, Point, Segment};
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use uuid::Uuid;

use super::cover::{hold_board_covers, uncovered};
use super::{RouteDraft, RouteRefusal, RouteRules, RoutedLeg, lattice_step, nm};

/// The tracks of a bus: their layer, width and the distance between the
/// centre lines of two neighbours.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BusStyle {
    pub layer: CopperLayer,
    pub width_mm: f64,
    pub pitch_mm: f64,
}

/// One net of a bus and where its tracks start.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BusMember {
    pub net: u32,
    pub anchor: Point,
}

/// The point of `net`'s copper on `layer` nearest `at`: a pad centre, a
/// track end or a via. `None` when the net has no copper there.
pub fn nearest_net_point(
    board: &PcbBoard,
    net: u32,
    layer: CopperLayer,
    at: Point,
) -> Option<Point> {
    let at = PointNm::from_mm(at, "point").ok()?;
    let on_layer = 1 << layer_bit(layer);
    collect_copper(board)
        .into_iter()
        .filter(|item| item.net == net && item.layers & on_layer != 0)
        .flat_map(|item| match (item.pad_center, item.shape) {
            (Some(center), _) => vec![center],
            (None, Shape::Capsule { a, b, .. }) => vec![a, b],
            (None, Shape::Disc { center, .. }) => vec![center],
            (None, _) => Vec::new(),
        })
        .min_by_key(|p| p.distance_sq(at))
        .map(PointNm::to_mm)
}

/// Where the centre line of `members` starts: the middle of their start
/// points. `None` for no member.
pub fn bus_start(members: &[BusMember]) -> Option<Point> {
    if members.is_empty() {
        return None;
    }
    let n = members.len() as f64;
    let (x, y) = members
        .iter()
        .fold((0.0, 0.0), |(x, y), m| (x + m.anchor.x, y + m.anchor.y));
    Some(Point::new(x / n, y / n))
}

/// The centre line of `members` from `from` to `to` around other nets'
/// copper, wide enough for every member: its corners after `from`, `to`
/// included. The first of [`bus_leg_candidates`].
pub fn route_bus_leg(
    board: &PcbBoard,
    members: &[BusMember],
    from: Point,
    to: Point,
    style: &BusStyle,
    rules: &RouteRules,
) -> Result<Vec<Point>, RouteRefusal> {
    bus_leg_candidates(board, members, from, to, style, rules)?
        .into_iter()
        .next()
        .ok_or(RouteRefusal::Blocked)
}

/// How many steps straight out of the members' start the candidates try
/// before they walk (#3495).
const EXIT_TRIES: i64 = 3;

/// The centre lines a leg of `members` from `from` to `to` can take, best
/// first, each as [`route_bus_leg`] gives it:
/// - the walkaround's own way (walked again from one step straight out of
///   the start when it leaves sideways);
/// - the ways that first leave straight out of the members' start, one to
///   [`EXIT_TRIES`] steps, then walk;
/// - the walkaround with the corner rule's bend flipped.
///
/// Each keeps the centre line's clearance. Whether the members along it
/// keep theirs (from the pair's own start vias of the other net, which the
/// centre line does not see) is the caller's check: it takes the first
/// candidate whose members fit (#3495, Caner 2026-12-03).
pub fn bus_leg_candidates(
    board: &PcbBoard,
    members: &[BusMember],
    from: Point,
    to: Point,
    style: &BusStyle,
    rules: &RouteRules,
) -> Result<Vec<Vec<Point>>, RouteRefusal> {
    let first = members.first().ok_or(RouteRefusal::Blocked)?;
    let nets: Vec<u32> = members.iter().map(|m| m.net).collect();
    let (a, b) = (nm(from)?, nm(to)?);
    let (width, pitch) = widths(style)?;
    let widest = bus_offsets(members.len(), pitch)
        .into_iter()
        .map(i64::abs)
        .max()
        .unwrap_or(0);
    let world = RouteWorld::with_reach(board, rules.clearance, rules.reach).with_kin(&nets);
    // The outer member's mitred corner reaches √2 offsets from a right-angle
    // bend: the centre line keeps room for one and a half.
    let walk = Walk {
        net: first.net,
        layers: 1 << layer_bit(style.layer),
        radius: widest * 3 / 2 + width / 2,
        rule: rules.corner,
        step: lattice_step(rules.grid_mm, a, b),
        budget: rules.budget,
    };
    let mut found: Vec<Vec<PointNm>> = Vec::new();
    if let Some(path) = walkaround(&world, a, b, &walk) {
        // A centre line that leaves its start sideways runs its members
        // along each other's start copper: it leaves straight out first,
        // one step.
        let path = match exit_step(members, a, b, walk.step)
            .filter(|_| leaves_sideways(&path, a, b, members))
        {
            Some(exit) => walkaround(&world, exit, b, &walk)
                .map(|rest| [vec![a], rest].concat())
                .unwrap_or(path),
            None => path,
        };
        found.push(path);
    }
    for steps in 1..=EXIT_TRIES {
        let exit = exit_step(members, a, b, walk.step * steps);
        if let Some(rest) = exit.and_then(|exit| walkaround(&world, exit, b, &walk)) {
            found.push([vec![a], rest].concat());
        }
    }
    let flipped = Walk {
        rule: walk.rule.flipped(),
        ..walk
    };
    if let Some(path) = walkaround(&world, a, b, &flipped) {
        found.push(path);
    }
    let mut candidates: Vec<Vec<Point>> = Vec::new();
    for path in found {
        let leg: Vec<Point> = path
            .into_iter()
            .skip(1)
            .map(|p| if p == b { to } else { p.to_mm() })
            .collect();
        if !candidates.contains(&leg) {
            candidates.push(leg);
        }
    }
    if candidates.is_empty() {
        return Err(RouteRefusal::Blocked);
    }
    Ok(candidates)
}

/// Across the members' start points: the line from the first to the last.
fn start_spread(members: &[BusMember]) -> Option<PointNm> {
    let (first, last) = (members.first()?, members.last()?);
    let spread = nm(last.anchor).ok()?.minus(nm(first.anchor).ok()?);
    (spread != PointNm::new(0, 0)).then_some(spread)
}

/// The way straight out of the members' start points, towards `b`: square
/// to the line across them.
fn exit_direction(members: &[BusMember], a: PointNm, b: PointNm) -> Option<PointNm> {
    let spread = start_spread(members)?;
    let out = PointNm::new(-spread.y, spread.x);
    Some(if out.dot(b.minus(a)) < 0 {
        PointNm::new(-out.x, -out.y)
    } else {
        out
    })
}

/// Whether the centre line `path` from the bus start `a` turns more than
/// 45° off the way straight out of the start points on its first leg.
fn leaves_sideways(path: &[PointNm], a: PointNm, b: PointNm, members: &[BusMember]) -> bool {
    let Some(out) = exit_direction(members, a, b) else {
        return false;
    };
    let Some(first) = path.iter().find(|&&p| p != a) else {
        return false;
    };
    let leg = first.minus(a);
    leg.cross(out).abs() > leg.dot(out)
}

/// One walk `step` straight out of the start points from `a`, when `a` is
/// where the members' centre line starts.
fn exit_step(members: &[BusMember], a: PointNm, b: PointNm, step: i64) -> Option<PointNm> {
    let start = nm(bus_start(members)?).ok()?;
    if members.len() < 2 || start != a {
        return None;
    }
    let out = exit_direction(members, a, b)?;
    let length = (out.x as f64).hypot(out.y as f64);
    let scale = step as f64 / length;
    Some(a.plus(PointNm::new(
        (out.x as f64 * scale).round() as i64,
        (out.y as f64 * scale).round() as i64,
    )))
}

/// The members' tracks along `centre`: each member at its offset, joined
/// straight from its start point, without the stretches a track of its net
/// on `board` (or an earlier one of these) already covers (#2492). Empty
/// for a centre line with no leg yet.
pub fn bus_tracks(
    board: &PcbBoard,
    members: &[BusMember],
    centre: &[Point],
    style: &BusStyle,
    ids: impl FnMut() -> Uuid,
) -> Result<Vec<Segment>, RouteRefusal> {
    bus_draft(board, members, centre, style, ids).map(|draft| draft.tracks)
}

/// [`bus_tracks`] as a draft that also holds the board tracks they were
/// trimmed against, so [`super::draft_fits`] refuses it once one of those
/// is gone or changed.
pub fn bus_draft(
    board: &PcbBoard,
    members: &[BusMember],
    centre: &[Point],
    style: &BusStyle,
    mut ids: impl FnMut() -> Uuid,
) -> Result<RouteDraft, RouteRefusal> {
    let centre: Vec<PointNm> = centre.iter().map(|&p| nm(p)).collect::<Result<_, _>>()?;
    let Some(heading) = centre
        .iter()
        .find(|&&p| p != centre[0])
        .map(|p| p.minus(centre[0]))
    else {
        return Ok(RouteDraft::default());
    };
    let (_, pitch) = widths(style)?;
    let mut ordered: Vec<(BusMember, PointNm)> = members
        .iter()
        .map(|m| nm(m.anchor).map(|anchor| (*m, anchor)))
        .collect::<Result<_, _>>()?;
    // Leftmost first: the member whose start lies farthest to the left of
    // the first leg takes the leftmost offset.
    ordered.sort_by_key(|(_, anchor)| std::cmp::Reverse(heading.cross(anchor.minus(centre[0]))));
    let offsets = bus_offsets(ordered.len(), pitch);
    let paths = parallel_paths(&centre, &offsets).ok_or(RouteRefusal::TooSharp)?;
    let layer = pcb_layer_token(PcbLayer::Copper(style.layer));
    let mut tracks: Vec<Segment> = Vec::new();
    let mut covers: Vec<Segment> = Vec::new();
    for ((member, anchor), path) in ordered.into_iter().zip(paths) {
        let mut points = vec![anchor];
        points.extend(path);
        points.dedup();
        let point = |p: PointNm| {
            if p == anchor {
                member.anchor
            } else {
                p.to_mm()
            }
        };
        for leg in points.windows(2) {
            let track = Segment {
                uuid: ids(),
                locked: false,
                attributes: Default::default(),
                start: point(leg[0]),
                end: point(leg[1]),
                width: style.width_mm,
                layer: layer.clone(),
                net: member.net,
                unknown_columns: Default::default(),
            };
            let pieces = {
                let left = uncovered(track, board.segments.iter().chain(&tracks), &mut ids);
                hold_board_covers(&mut covers, board, &left.covers);
                left.pieces
            };
            tracks.extend(pieces);
        }
    }
    let mut draft = RouteDraft::default();
    draft.add(RoutedLeg {
        tracks,
        covers,
        ..RoutedLeg::default()
    });
    Ok(draft)
}

/// What rounding the members' corners to whole nm can take off the gap
/// between two neighbours, added to the pitch: a gap set exactly at the
/// rule clearance stays legal on a diagonal leg.
const ROUNDING_NM: i64 = 4;

/// The width and pitch in nm, the pitch with [`ROUNDING_NM`] added;
/// refused when one is not a length the geometry can hold or the pitch
/// leaves no room for the width.
fn widths(style: &BusStyle) -> Result<(i64, i64), RouteRefusal> {
    let width = mm_to_nm(style.width_mm, "track width")
        .map_err(|_| RouteRefusal::Unrepresentable)?
        .abs();
    let pitch = mm_to_nm(style.pitch_mm, "bus pitch")
        .map_err(|_| RouteRefusal::Unrepresentable)?
        .abs();
    if pitch <= width {
        return Err(RouteRefusal::Unrepresentable);
    }
    Ok((width, pitch + ROUNDING_NM))
}
