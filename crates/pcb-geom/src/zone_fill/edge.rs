//! The board outline clearance a pour keeps when it fills (#4299). The
//! board's outline is cut back by the gap the board outline clearance rule
//! sets for the pour's net, and each through cutout is grown by that gap or
//! by the pour's own clearance, whichever is larger. The fill is cut to that
//! area before thin parts and islands go, so a sliver left along the edge is
//! removed by the same passes, and spokes and hatch strokes stop at the gap
//! as they stop at other copper.
//!
//! The rule is resolved above this crate (`signex_drc::DrcRules::pour_edge_gaps`),
//! so a caller hands the gaps in as [`EdgeGaps`]. None, or a gap of 0, fills
//! as before: up to the outline and the cutouts.

use std::collections::BTreeMap;

use signex_types::pcb::{PcbBoard, Point, Zone};
use uuid::Uuid;

use super::ring_nm;
use crate::copper::layer_mask;
use crate::region::{Polygon, chord_sag, difference, offset};
use crate::units::{PointNm, mm_to_nm};

/// The board outline clearance each pour keeps, nm, by its net and copper
/// layer (a [`crate::layer_bit`] mask). A pour not listed keeps none.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct EdgeGaps {
    gaps: BTreeMap<(u32, u32), i64>,
    /// The edge a pour keeps its gap from when that is not the board's
    /// outline, by the pour's uuid: a panel's copy of a pour keeps it from
    /// its own copy's outline, not the panel frame (#4299,
    /// [`crate::panel::panel_edge_gaps`]).
    edges: BTreeMap<Uuid, Vec<PointNm>>,
}

impl EdgeGaps {
    /// No gap for any pour: the fill as it was before #4299.
    pub const fn none() -> Self {
        Self {
            gaps: BTreeMap::new(),
            edges: BTreeMap::new(),
        }
    }

    /// Pours of `net` on `layers` keep `gap` nm; a gap of 0 or less is
    /// none.
    pub(crate) fn keep(&mut self, net: u32, layers: u32, gap: i64) {
        if gap > 0 {
            self.gaps.insert((net, layers), gap);
        }
    }

    /// The pour `zone` keeps its gap from `outline` rather than from the
    /// board's outline. An outline the geometry cannot hold is left out, so
    /// that pour keeps it from the board's outline.
    pub(crate) fn keep_from(&mut self, zone: Uuid, outline: &[Point]) {
        if let Some(ring) = ring_nm(outline).filter(|ring| ring.len() >= 3) {
            self.edges.insert(zone, ring);
        }
    }

    /// The edge the pour `zone` keeps its gap from, when not the board's
    /// outline.
    fn edge_of(&self, zone: Uuid) -> Option<&[PointNm]> {
        self.edges.get(&zone).map(Vec::as_slice)
    }

    /// Whether the pour `zone` keeps its gap from an edge of its own (a
    /// panel copy's outline), even a gap of 0.
    pub(super) fn has_own_edge(&self, zone: Uuid) -> bool {
        self.edges.contains_key(&zone)
    }

    /// The gap `gap(net, layers)` gives for each pour of `board`, nm; a gap
    /// of 0 or less is no gap.
    pub fn of_pours(board: &PcbBoard, gap: impl Fn(u32, u32) -> i64) -> Self {
        let gaps = (board.zones.iter())
            .filter(|zone| zone.is_pour())
            .map(|zone| {
                let layers = layer_mask(std::iter::once(zone.layer.as_str()));
                ((zone.net, layers), gap(zone.net, layers))
            })
            .filter(|(_, nm)| *nm > 0)
            .collect();
        Self {
            gaps,
            edges: BTreeMap::new(),
        }
    }

    /// The gap a pour of `net` on `layers` keeps, nm; 0 for none.
    pub fn of(&self, net: u32, layers: u32) -> i64 {
        self.gaps.get(&(net, layers)).copied().unwrap_or(0)
    }

    /// The gap the pour `zone` on `layers` keeps, nm: its own edge clearance
    /// when it has one (#4380, [`Zone::pour_edge_clearance_mm`]), smaller or
    /// larger than the rule's, else [`Self::of`] its net and layers; 0 for
    /// none.
    pub fn of_zone(&self, zone: &Zone, layers: u32) -> i64 {
        match zone.pour_edge_clearance_mm() {
            Some(mm) => mm_to_nm(mm, "zone.edge_clearance").unwrap_or(0),
            None => self.of(zone.net, layers),
        }
    }

    /// Whether no pour keeps a gap: the fill is the one before #4299.
    pub fn is_empty(&self) -> bool {
        self.gaps.is_empty()
    }
}

/// The area `zone` may fill, kept `gap` nm inside its edge (the board
/// outline, or the edge `gaps` gives the pour) and clear of each through
/// cutout by the larger of `gap` and the pour's clearance; `None` for a
/// board with no outline. A clearance the geometry cannot hold leaves the
/// cutouts at `gap`: such a pour is refused anyway (`Unfilled::Clearance`).
/// A gap of 0 grows nothing, as [`kept_area`] with no gap.
pub(super) fn pour_area(
    board: &PcbBoard,
    zone: &Zone,
    gaps: &EdgeGaps,
    gap: i64,
) -> Option<Vec<Polygon>> {
    let clearance = mm_to_nm(zone.pour_clearance_mm(board), "zone.clearance").unwrap_or(gap);
    let outline = match gaps.edge_of(zone.uuid) {
        Some(edge) => edge.to_vec(),
        None => ring_nm(&board.outline).filter(|r| r.len() >= 3)?,
    };
    let cutout = if gap > 0 { gap.max(clearance) } else { 0 };
    kept_area_within(board, outline, gap, cutout)
}

/// The area the board outline encloses less the through cutouts, the
/// sketch's and the placed parts' (#3201), the outline cut back by `edge`
/// nm and the cutouts grown by `cutout` nm; `None` for a board with no
/// outline (or one the geometry cannot hold), whose pours are not clipped.
/// With both 0 nothing is grown, so the area is the one before #4299.
pub(super) fn kept_area(board: &PcbBoard, edge: i64, cutout: i64) -> Option<Vec<Polygon>> {
    let outline = ring_nm(&board.outline).filter(|r| r.len() >= 3)?;
    kept_area_within(board, outline, edge, cutout)
}

/// [`kept_area`] with `outline` as the edge.
fn kept_area_within(
    board: &PcbBoard,
    outline: Vec<PointNm>,
    edge: i64,
    cutout: i64,
) -> Option<Vec<Polygon>> {
    let cutouts: Vec<Polygon> = board
        .cutouts()
        .iter()
        .filter(|cutout| cutout.through)
        .filter_map(|cutout| ring_nm(&cutout.boundary).filter(|r| r.len() >= 3))
        .map(|ring| Polygon::new(ring, Vec::new()))
        .collect();
    let mut area = vec![Polygon::new(outline, Vec::new())];
    if edge > 0 {
        area = offset(&area, -grown_by(edge));
    }
    let cutouts = match cutout > 0 {
        true => offset(&cutouts, grown_by(cutout)),
        false => cutouts,
    };
    Some(difference(&area, &cutouts))
}

/// How far to grow for a gap of `gap` nm: the gap, the chord sag of a
/// rounded corner (which falls inside the true arc) and the nm the polygon
/// library rounds to, as the obstacles grow (`Obstacles::grown_by`), so no
/// fill corner ends closer than the gap.
fn grown_by(gap: i64) -> i64 {
    gap + chord_sag(gap) + 2
}

#[cfg(test)]
#[path = "edge_tests.rs"]
mod tests;
