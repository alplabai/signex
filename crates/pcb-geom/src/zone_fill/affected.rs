//! The pours whose fill can change between two boards (#3957), so that a
//! drag refills only those. Over-including is safe, missing one draws a
//! wrong fill. The rules and why they are enough: `docs/PCB_TOOLS.md`,
//! "Polygon Pour", "Refill after a move".

use std::collections::BTreeSet;

use signex_types::pcb::{PcbBoard, Zone};

use super::changes::{Changes, changes};
use super::{pour_fill_order, zone_area};
use crate::copper::layer_mask;
use crate::rect::RectNm;
use crate::region::chord_sag;
use crate::units::mm_to_nm;

/// Room for the rounding of a grown shape's box, nm.
const SLACK: i64 = 10_000;

/// Where a pour can read copper: its layers, its outline's box and its
/// clearance.
#[derive(Debug, Clone, Copy)]
pub(super) struct PourReach {
    layers: u32,
    bounds: RectNm,
    clearance: i64,
}

impl PourReach {
    /// `None` when the geometry cannot hold the pour's outline or clearance.
    fn of(board: &PcbBoard, zone: &Zone) -> Option<Self> {
        let bounds = zone_area(zone)?.bounds()?;
        let clearance = mm_to_nm(zone.pour_clearance_mm(board), "zone.clearance").ok()?;
        Some(Self {
            layers: layer_mask(std::iter::once(zone.layer.as_str())),
            bounds,
            clearance,
        })
    }

    /// What `fill_pour` reads copper inside: the outline's box grown by the
    /// clearance.
    fn reach(&self) -> RectNm {
        self.bounds.inflate(self.clearance)
    }
}

/// The pours of `after` (indices of `PcbBoard::zones`) whose fill can differ
/// from their fill on `before`; `None` when something every pour reads
/// changed (`changes`), and every pour must fill again.
pub fn zones_affected_by(before: &PcbBoard, after: &PcbBoard) -> Option<BTreeSet<usize>> {
    let changes = changes(before, after)?;
    let mut set = by_overlap(after, &changes);
    set.extend(by_net(after, &changes));
    close_over_fill_order(after, &mut set);
    Some(set)
}

/// Rule (a): the pours whose reach, on a layer they share, the changed
/// copper meets at its old or its new place. A pour the geometry cannot
/// place is taken.
pub(super) fn by_overlap(board: &PcbBoard, changes: &Changes) -> BTreeSet<usize> {
    pour_fill_order(board)
        .into_iter()
        .filter(|&index| match PourReach::of(board, &board.zones[index]) {
            Some(pour) => changes.touches.iter().any(|touch| {
                let grown = touch.bounds.inflate(pour.clearance + SLACK);
                touch.layers & pour.layers != 0 && grown.intersects(&pour.reach())
            }),
            None => true,
        })
        .collect()
}

/// Rule (b): the pours of a net a changed pad has. Their thermal relief
/// rings reach out by the air gap, which can be wider than the clearance.
pub(super) fn by_net(board: &PcbBoard, changes: &Changes) -> BTreeSet<usize> {
    pour_fill_order(board)
        .into_iter()
        .filter(|&index| {
            let net = board.zones[index].net;
            net != 0 && changes.pad_nets.contains(&net)
        })
        .collect()
}

/// Rule (c): every pour that fills after one in `set` and clears that one's
/// fill (`obstacles::earlier_fills`) joins it, until none is added. One
/// pass in fill order is enough: a pour only cuts the ones after it.
pub(super) fn close_over_fill_order(board: &PcbBoard, set: &mut BTreeSet<usize>) {
    let order = pour_fill_order(board);
    let reach: Vec<Option<PourReach>> = order
        .iter()
        .map(|&index| PourReach::of(board, &board.zones[index]))
        .collect();
    for (at, &index) in order.iter().enumerate() {
        if !set.contains(&index) {
            continue;
        }
        for (later_at, &later) in order.iter().enumerate().skip(at + 1) {
            if cuts(board, (index, reach[at]), (later, reach[later_at])) {
                set.insert(later);
            }
        }
    }
}

/// Whether the fill of the pour `earlier` can cut the pour `later`, filled
/// after it: they share a layer, `later` clears `earlier`'s net, and the
/// earlier outline grown by the later clearance meets the later reach. A
/// pour the geometry cannot place cuts and is cut.
fn cuts(
    board: &PcbBoard,
    earlier: (usize, Option<PourReach>),
    later: (usize, Option<PourReach>),
) -> bool {
    let (net, later_net) = (board.zones[earlier.0].net, board.zones[later.0].net);
    if later_net != 0 && net == later_net {
        return false;
    }
    let (Some(earlier), Some(later)) = (earlier.1, later.1) else {
        return true;
    };
    let by = later.clearance + chord_sag(later.clearance) + 2 + SLACK;
    earlier.layers & later.layers != 0 && earlier.bounds.inflate(by).intersects(&later.reach())
}
