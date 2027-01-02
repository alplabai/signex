//! Pockets (#3201): a pocket that overlaps another cutout or pocket
//! ([`ViolationKind::PocketOverlap`]), and a pocket that cuts through copper
//! on the face it is milled from ([`ViolationKind::PocketCopper`]). Built-in
//! rules: they need no rule text and have no limit.
//!
//! A placed part's own pockets and cutouts (`Footprint::cutouts`) are
//! named by their part. A board sketch cutout has no item of its own yet,
//! so an overlap is reported only where a part's cutout takes part, and a
//! board sketch pocket over copper names the copper alone. Inner layers a
//! deep pocket reaches are not checked yet: only the face copper.

use signex_types::pcb::PcbBoard;
use signex_types::pcb_layer::CopperLayer;
use signex_types::pcb_sketch::PcbCutout;
use signex_types::sketch::attr::PocketSide;
use uuid::Uuid;

use pcb_geom::{
    CopperItem, ItemRef, PointNm, Shape, ccw_ring, collect_copper, layer_bit, no_net_copper,
};

use crate::{Violation, ViolationKind};

/// One cutout or pocket in board nm, with the part that owns it.
struct Opening {
    owner: Option<Uuid>,
    pocket: Option<PocketSide>,
    ring: Vec<PointNm>,
}

impl Opening {
    fn shape(&self) -> Shape {
        Shape::Polygon {
            ring: ccw_ring(self.ring.clone()),
            radius: 0,
        }
    }

    /// The middle of the ring's corners, where a finding is put.
    fn middle(&self) -> PointNm {
        let n = self.ring.len() as i64;
        let (x, y) = self
            .ring
            .iter()
            .fold((0i64, 0i64), |(x, y), p| (x + p.x, y + p.y));
        PointNm::new(x / n, y / n)
    }
}

pub(crate) fn violations(board: &PcbBoard) -> Vec<Violation> {
    let openings = openings(board);
    if openings.iter().all(|o| o.pocket.is_none()) {
        return Vec::new();
    }
    let mut found = overlaps(&openings);
    let mut copper = collect_copper(board);
    copper.extend(no_net_copper(board));
    found.extend(through_copper(&openings, &copper));
    found
}

/// The board sketch's cutouts, then each part's, in board nm. A ring that
/// does not convert, or has fewer than three corners, is left out.
fn openings(board: &PcbBoard) -> Vec<Opening> {
    let sketch = board
        .sketch
        .iter()
        .flat_map(|s| s.cutouts.iter().cloned())
        .map(|c| (None, c));
    let placed = board
        .footprints
        .iter()
        .flat_map(|fp| fp.placed_cutouts().map(move |c| (Some(fp.uuid), c)));
    sketch
        .chain(placed)
        .filter_map(|(owner, cutout)| opening(owner, &cutout))
        .collect()
}

fn opening(owner: Option<Uuid>, cutout: &PcbCutout) -> Option<Opening> {
    let ring = cutout
        .boundary
        .iter()
        .map(|&p| PointNm::from_mm(p, "cutout.boundary"))
        .collect::<Result<Vec<_>, _>>()
        .ok()
        .filter(|ring| ring.len() >= 3)?;
    Some(Opening {
        owner,
        pocket: (!cutout.through).then_some(cutout.side),
        ring,
    })
}

/// A pocket and another cutout or pocket that share a point, where at
/// least one of the two is a part's.
fn overlaps(openings: &[Opening]) -> Vec<Violation> {
    let mut found = Vec::new();
    for (i, a) in openings.iter().enumerate() {
        for b in &openings[i + 1..] {
            let pocket = a.pocket.is_some() || b.pocket.is_some();
            let named = a.owner.is_some() || b.owner.is_some();
            if !pocket || !named || !a.shape().overlaps_polygon(&b.ring) {
                continue;
            }
            let mut items: Vec<ItemRef> = [a.owner, b.owner]
                .into_iter()
                .flatten()
                .map(ItemRef::Footprint)
                .collect();
            items.sort_unstable();
            items.dedup();
            found.push(finding(
                ViolationKind::PocketOverlap,
                items,
                0,
                0,
                a.middle(),
            ));
        }
    }
    found
}

/// Copper on a pocket's face that the pocket's area reaches.
fn through_copper(openings: &[Opening], copper: &[CopperItem]) -> Vec<Violation> {
    let mut found = Vec::new();
    for opening in openings {
        let Some(side) = opening.pocket else {
            continue;
        };
        let face = match side {
            PocketSide::Top => CopperLayer::Top,
            PocketSide::Bottom => CopperLayer::Bottom,
        };
        let bit = 1u32 << layer_bit(face);
        for item in copper.iter().filter(|c| c.layers & bit != 0) {
            if !item.shape.overlaps_polygon(&opening.ring) {
                continue;
            }
            let mut items: Vec<ItemRef> =
                opening.owner.map(ItemRef::Footprint).into_iter().collect();
            items.push(item.item);
            items.sort_unstable();
            items.dedup();
            found.push(finding(
                ViolationKind::PocketCopper,
                items,
                item.net,
                bit,
                opening.middle(),
            ));
        }
    }
    found
}

fn finding(
    kind: ViolationKind,
    items: Vec<ItemRef>,
    net: u32,
    layers: u32,
    at: PointNm,
) -> Violation {
    Violation {
        kind,
        items,
        nets: (net, net),
        layers,
        at,
        measured_nm: 0,
        required_nm: 0,
        keepout: None,
        rule: None,
        length_group: None,
        courtyard: None,
    }
}

#[cfg(test)]
#[path = "pockets_tests.rs"]
mod tests;
