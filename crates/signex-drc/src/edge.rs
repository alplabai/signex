//! Board-edge clearance (#2435): copper closer to the board outline than a
//! written rule's minimum, one finding per item at its closest point. The
//! copper of no net counts too (#2515): pads, tracks, arcs and vias of net
//! 0, and drawings and strings on copper; so does the copper of zones
//! (#4257): solid zones as the Gerbers write them and the pours' fills. The
//! outline is the board's saved outline; cutouts inside the board are not
//! edges here yet.

use std::collections::HashMap;

use signex_types::pcb::PcbBoard;

use pcb_geom::{
    CopperItem, FillGap, FillIndex, GeomError, ItemRef, PointNm, Polygon, Shape, Workers,
};

use crate::near::{gap_under, near_pairs};
use crate::user_rules::LimitKind;
use crate::{DrcRules, Violation};

/// The copper of one zone: a solid zone's area or a pour's fill.
pub(crate) struct ZoneCopper<'a> {
    pub(crate) item: ItemRef,
    pub(crate) net: u32,
    pub(crate) layers: u32,
    pub(crate) pieces: &'a [Polygon],
}

/// The edge findings of the board's netted copper `items`, its copper of
/// no net `no_net` and its `zones`, the copper the run's other checks read;
/// the zones are asked for only when a rule sets an edge clearance. An error
/// when an outline point does not convert: the check is skipped, never
/// run against an outline that joins the point's neighbours.
pub(crate) fn violations<'a>(
    board: &PcbBoard,
    rules: &DrcRules,
    items: &[CopperItem],
    no_net: &[CopperItem],
    zones: impl FnOnce() -> Vec<ZoneCopper<'a>>,
    workers: &dyn Workers,
) -> Result<Vec<Violation>, GeomError> {
    if !rules.sets(LimitKind::MinEdgeClearance) {
        return Ok(Vec::new());
    }
    let edges = outline_edges(board)?;
    if edges.is_empty() {
        return Ok(Vec::new());
    }
    let copper: Vec<&CopperItem> = items.iter().chain(no_net).collect();
    let mut shapes: Vec<Shape> = edges.clone();
    shapes.extend(copper.iter().map(|c| c.shape.clone()));
    let limits: Vec<_> = copper
        .iter()
        .map(|c| rules.object_limit(LimitKind::MinEdgeClearance, c.net, c.layers))
        .collect();
    let reach = rules.widest_limit(LimitKind::MinEdgeClearance);
    let n = edges.len();
    let pairs = near_pairs(&shapes, reach, |i, j| i < n && j >= n);
    // The closest edge of each item (an arc's chords are one item).
    let mut worst: HashMap<ItemRef, Violation> = HashMap::new();
    for (edge, slot) in pairs {
        let item = &copper[slot - n];
        let Some((limit, rule)) = &limits[slot - n] else {
            continue;
        };
        let Some((gap, at)) = gap_under(&shapes[edge], &item.shape, *limit) else {
            continue;
        };
        let held = worst.get(&item.item);
        if held.is_some_and(|v| v.measured_nm <= gap) {
            continue;
        }
        worst.insert(
            item.item,
            Violation {
                kind: LimitKind::MinEdgeClearance.violation(),
                items: vec![item.item],
                nets: (item.net, item.net),
                layers: item.layers,
                at,
                measured_nm: gap,
                required_nm: *limit,
                keepout: None,
                rule: Some(rule.clone()),
            },
        );
    }
    let mut found: Vec<Violation> = worst.into_values().collect();
    found.extend(zone_violations(rules, &edges, zones(), reach, workers));
    Ok(found)
}

/// One finding per zone closer to `edges` than its limit, at its closest
/// point; of equally close edges, at the first.
fn zone_violations(
    rules: &DrcRules,
    edges: &[Shape],
    zones: Vec<ZoneCopper<'_>>,
    reach: i64,
    workers: &dyn Workers,
) -> Vec<Violation> {
    let zones: Vec<(ZoneCopper<'_>, (i64, String))> = (zones.into_iter())
        .filter_map(|zone| {
            let limit = rules.object_limit(LimitKind::MinEdgeClearance, zone.net, zone.layers)?;
            Some((zone, limit))
        })
        .collect();
    if zones.is_empty() {
        return Vec::new();
    }
    let index = FillIndex::new(zones.iter().map(|(z, _)| (z.layers, z.pieces)), workers);
    let mut nearest: Vec<Option<FillGap>> = vec![None; zones.len()];
    for edge in edges {
        for gap in index.near_shape(edge, u32::MAX, reach, |_| true) {
            let held = &mut nearest[gap.fill];
            if held.is_none_or(|held| is_nearer(&gap, &held)) {
                *held = Some(gap);
            }
        }
    }
    (zones.into_iter().zip(nearest))
        .filter_map(|((zone, (limit, rule)), gap)| {
            let (measured_nm, at) = zone_gap_under(&gap?, limit)?;
            Some(Violation {
                kind: LimitKind::MinEdgeClearance.violation(),
                items: vec![zone.item],
                nets: (zone.net, zone.net),
                layers: zone.layers,
                at,
                measured_nm,
                required_nm: limit,
                keepout: None,
                rule: Some(rule),
            })
        })
        .collect()
}

/// Whether the gap `new` is closer than `old`: a touch before any distance.
fn is_nearer(new: &FillGap, old: &FillGap) -> bool {
    if new.touches || old.touches {
        return new.touches && !old.touches;
    }
    match (&new.separation, &old.separation) {
        (Some(new), Some(old)) => new.is_nearer_than(old),
        (new, old) => new.is_some() && old.is_none(),
    }
}

/// [`gap_under`] of a zone's `gap` to an edge.
fn zone_gap_under(gap: &FillGap, limit: i64) -> Option<(i64, PointNm)> {
    if gap.touches {
        return Some((0, gap.at));
    }
    let separation = gap.separation.filter(|s| s.is_under(limit))?;
    let measured = separation.distance_nm().min(limit - 1).max(0);
    Some((measured, gap.at))
}

/// The outline's sides as zero-width capsules, closed; an error when a
/// point does not convert.
fn outline_edges(board: &PcbBoard) -> Result<Vec<Shape>, GeomError> {
    let points = board
        .outline
        .iter()
        .map(|&p| PointNm::from_mm(p, "board outline"))
        .collect::<Result<Vec<PointNm>, GeomError>>()?;
    if points.len() < 2 {
        return Ok(Vec::new());
    }
    let mut edges: Vec<Shape> = points
        .windows(2)
        .map(|w| Shape::Capsule {
            a: w[0],
            b: w[1],
            radius: 0,
        })
        .collect();
    if points.len() > 2 {
        edges.push(Shape::Capsule {
            a: points[points.len() - 1],
            b: points[0],
            radius: 0,
        });
    }
    Ok(edges)
}
