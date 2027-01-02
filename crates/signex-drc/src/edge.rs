//! Board-edge clearance (#2435): copper closer to the board outline than a
//! written rule's minimum, one finding per item at its closest point. The
//! copper of no net counts too (#2515): pads, tracks, arcs and vias of net
//! 0, and drawings and strings on copper; so does the copper of zones
//! (#4257): solid zones as the Gerbers write them and the pours' fills. A
//! pour with its own edge clearance (#4380) is held to that value instead,
//! with or without a rule. The outline is the board's saved outline;
//! cutouts inside the board are not edges here yet.

use std::collections::HashMap;

use signex_types::pcb::PcbBoard;

use pcb_geom::{CopperItem, FillGap, FillIndex, GeomError, ItemRef, PointNm, Shape, Workers};

use crate::near::{CutShapes, near_pairs};
use crate::pours::PourCopper;
use crate::solid_zones::Solid;
use crate::user_rules::LimitKind;
use crate::{DrcRules, Violation};

/// The zones' copper as the run's other checks read it: the solid zones'
/// areas and the pours' fills.
pub(crate) struct Zones<'a> {
    pub(crate) solids: &'a [Solid],
    pub(crate) pours: &'a PourCopper<'a>,
}

/// A zone the edge findings name, its copper being held by an index.
struct Party {
    item: ItemRef,
    net: u32,
    layers: u32,
    /// A pour's own board-edge clearance, nm (#4380): its limit in place
    /// of the rule's, wider or narrower; 0 checks nothing.
    own: Option<i64>,
}

/// The edge findings of the board's netted copper `items`, its copper of
/// no net `no_net` and its `zones`, the copper the run's other checks
/// read. An error when an outline point does not convert: the check is
/// skipped, never run against an outline that joins the point's neighbours.
pub(crate) fn violations(
    board: &PcbBoard,
    rules: &DrcRules,
    items: &[CopperItem],
    no_net: &[CopperItem],
    zones: &Zones<'_>,
    workers: &dyn Workers,
) -> Result<Vec<Violation>, GeomError> {
    // A pour's own edge clearance is checked with no edge rule too (#4380).
    let ruled = rules.sets(LimitKind::MinEdgeClearance);
    let PourCopper { pours, index } = zones.pours;
    let widest_own = (pours.iter()).filter_map(|p| p.edge_clearance).max();
    if !ruled && widest_own.is_none_or(|nm| nm <= 0) {
        return Ok(Vec::new());
    }
    let edges = outline_edges(board)?;
    if edges.is_empty() {
        return Ok(Vec::new());
    }
    let copper: Vec<&CopperItem> = if ruled {
        items.iter().chain(no_net).collect()
    } else {
        Vec::new()
    };
    let mut shapes: Vec<Shape> = edges.clone();
    shapes.extend(copper.iter().map(|c| c.shape.clone()));
    let limits: Vec<_> = copper
        .iter()
        .map(|c| rules.object_limit(LimitKind::MinEdgeClearance, c.net, c.layers))
        .collect();
    let reach = rules.widest_limit(LimitKind::MinEdgeClearance);
    let zone_reach = reach.max(widest_own.unwrap_or(0));
    let n = edges.len();
    let pairs = near_pairs(&shapes, reach, |i, j| i < n && j >= n);
    // The closest edge of each item (an arc's chords are one item).
    let mut worst: HashMap<ItemRef, Violation> = HashMap::new();
    let cut = CutShapes::new(&shapes);
    for (edge, slot) in pairs {
        let item = &copper[slot - n];
        let Some((limit, rule)) = &limits[slot - n] else {
            continue;
        };
        // `shapes[slot]` is `item.shape`: the copper follows the edges.
        let Some((gap, at)) = cut.gap_under(edge, slot, *limit) else {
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
                length_group: None,
                courtyard: None,
            },
        );
    }
    let mut found: Vec<Violation> = worst.into_values().collect();
    let solids = zones.solids.iter();
    if ruled {
        let parties = solids.clone().map(|s| Party {
            item: s.item,
            net: s.net,
            layers: s.layers,
            own: None,
        });
        let solid_index = FillIndex::new(solids.map(|s| (s.layers, s.pieces.as_slice())), workers);
        found.extend(zone_violations(rules, &edges, parties, &solid_index, reach));
    }
    let parties = pours.iter().map(|p| Party {
        item: p.item,
        net: p.fill.net,
        layers: p.fill.layers,
        own: p.edge_clearance,
    });
    found.extend(zone_violations(rules, &edges, parties, index, zone_reach));
    Ok(found)
}

/// A limit in nm and the written rule that set it; none for a pour's own
/// edge clearance.
type HeldTo = (i64, Option<String>);

/// The limit `zone` is held to and the written rule that set it: its own
/// edge clearance when it has one (none for 0), else the rule's.
fn zone_limit(rules: &DrcRules, zone: &Party) -> Option<HeldTo> {
    match zone.own {
        Some(nm) => (nm > 0).then_some((nm, None)),
        None if rules.sets(LimitKind::MinEdgeClearance) => {
            let (nm, rule) =
                rules.object_limit(LimitKind::MinEdgeClearance, zone.net, zone.layers)?;
            Some((nm, Some(rule)))
        }
        None => None,
    }
}

/// One finding per zone of `zones`, listed as in `index`, that is closer to
/// `edges` than its limit, at its closest point; of equally close edges, at
/// the first.
fn zone_violations(
    rules: &DrcRules,
    edges: &[Shape],
    zones: impl Iterator<Item = Party>,
    index: &FillIndex,
    reach: i64,
) -> Vec<Violation> {
    let zones: Vec<(Party, Option<HeldTo>)> = zones
        .map(|zone| {
            let limit = zone_limit(rules, &zone);
            (zone, limit)
        })
        .collect();
    let mut nearest: Vec<Option<FillGap>> = vec![None; zones.len()];
    for edge in edges {
        for gap in index.near_shape(edge, u32::MAX, reach, |i| zones[i].1.is_some()) {
            let held = &mut nearest[gap.fill];
            if held.is_none_or(|held| is_nearer(&gap, &held)) {
                *held = Some(gap);
            }
        }
    }
    (zones.into_iter().zip(nearest))
        .filter_map(|((zone, limit), gap)| {
            let (limit, rule) = limit?;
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
                rule,
                length_group: None,
                courtyard: None,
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

/// [`crate::near::gap_under`] of a zone's `gap` to an edge.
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
