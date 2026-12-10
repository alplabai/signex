//! Board-edge clearance (#2435): copper closer to the board outline than a
//! written rule's minimum, one finding per item at its closest point. The
//! copper of no net counts too (#2515): pads, tracks, arcs and vias of net
//! 0, and drawings and strings on copper. The outline is the board's saved
//! outline; cutouts inside the board are not edges here yet.

use std::collections::HashMap;

use signex_types::pcb::PcbBoard;

use pcb_geom::{CopperItem, GeomError, ItemRef, PointNm, Shape};

use crate::near::{gap_under, near_pairs};
use crate::user_rules::LimitKind;
use crate::{DrcRules, Violation};

/// The edge findings of the board's netted copper `items` and its copper
/// of no net `no_net`, the lists the run's copper check reads. An error
/// when an outline point does not convert: the check is skipped, never
/// run against an outline that joins the point's neighbours.
pub(crate) fn violations(
    board: &PcbBoard,
    rules: &DrcRules,
    items: &[CopperItem],
    no_net: &[CopperItem],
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
    Ok(worst.into_values().collect())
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
