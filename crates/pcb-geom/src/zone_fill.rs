//! Polygon pour fills (#2216): the copper a pour holds.
//!
//! A pour's fill is its outline less its holes, less the copper of every
//! other net on its layer grown by the pour's clearance, less the keepouts
//! that keep pours off that layer and the pockets that cut into it (#3206,
//! `crate::pocket_copper`), inside the board outline. Copper of the
//! pour's own net is filled over; a pad of its net is joined solidly, or
//! with Thermal Relief on through spokes across an air gap (#2580, module
//! `relief`). Pours fill in priority order (a higher `Zone::priority` first,
//! then board order), and each clears the fills of other nets' pours filled
//! before it. Islands below the pour's minimum area, and with
//! `remove_dead_islands` those touching no copper of its net, are dropped.
//! A shelved pour (`Zone::is_shelved_pour`) has no fill and clears nothing;
//! an unfilled one (`Zone::is_unfilled_pour`, #2506) neither, and is listed
//! as [`Unfilled::UntilRepour`]. A pour's corners (#2578) shape its outline
//! before the cut-outs, and a hatched pour (#2579) is hatched before its
//! islands are dropped (`shape`).
//! Rules and what is not modelled: `docs/PCB_TOOLS.md`, "Polygon Pour".

mod affected;
mod changes;
mod islands;
mod laid_on;
mod obstacles;
mod refill;
mod relief;
mod shape;

pub use affected::zones_affected_by;
pub use refill::zone_fills_after;
pub use shape::shaped_outline_mm;

use std::cmp::Reverse;
use std::collections::BTreeSet;

use signex_types::pcb::{PcbBoard, Zone};
use uuid::Uuid;

use crate::copper::layer_mask;
use crate::region::{Polygon, difference, intersection, offset};
use crate::units::{PointNm, mm_to_nm};
use obstacles::{GrownFills, Obstacles};

/// The fill of one pour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneFill {
    pub zone: Uuid,
    /// The pour's position in `PcbBoard::zones`.
    pub index: usize,
    pub net: u32,
    /// The pour's copper layer, as a [`crate::layer_bit`] mask.
    pub layers: u32,
    /// The separate areas of copper; empty when nothing is left to fill.
    pub pieces: Vec<Polygon>,
    /// How many islands the pour's island rules dropped.
    pub islands_removed: usize,
}

impl ZoneFill {
    /// The copper area of the fill, in mm².
    pub fn area_mm2(&self) -> f64 {
        let twice: i128 = self.pieces.iter().map(Polygon::twice_area).sum();
        twice as f64 / 2.0e12
    }
}

/// Why a pour has no fill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unfilled {
    /// Its layer is no copper layer.
    NoCopperLayer,
    /// Its outline has fewer than three corners the geometry can hold.
    Outline,
    /// Its clearance is not a length the geometry can hold.
    Clearance,
    /// It was unfilled (`Zone::unfilled`, #2506) and holds no copper until
    /// the next Repour.
    UntilRepour,
    /// Its hatch (#2579) is finer than the fill draws: more than
    /// 2000 lines across (`shape::MAX_HATCH_LINES`), or a width or gap the geometry
    /// cannot hold.
    Hatch,
}

impl Unfilled {
    /// Whether the pour should hold copper its fill could not compute
    /// (#4012, #4013): its outline, clearance or hatch is beyond what the
    /// geometry holds. A pour on no copper layer holds no copper, and one
    /// unfilled until Repour holds none by the user's choice.
    pub fn is_failure(self) -> bool {
        match self {
            Self::Outline | Self::Clearance | Self::Hatch => true,
            Self::NoCopperLayer | Self::UntilRepour => false,
        }
    }

    /// A stable name for reports: what a catalog message selects on and a
    /// check report's reader matches.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NoCopperLayer => "no-copper-layer",
            Self::Outline => "outline",
            Self::Clearance => "clearance",
            Self::UntilRepour => "until-repour",
            Self::Hatch => "hatch",
        }
    }
}

/// A pour whose fill could not be computed ([`Unfilled::is_failure`]): its
/// copper is in no output and no check (#4012, #4013).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FailedFill {
    pub zone: Uuid,
    pub why: Unfilled,
}

/// The fills of a board's pours, in board order, and why the pours with
/// none have none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ZoneFills {
    fills: Vec<ZoneFill>,
    /// `(index in PcbBoard::zones, zone, why)`, in board order.
    unfilled: Vec<(usize, Uuid, Unfilled)>,
    /// The pockets whose depth the stack cannot place (#3206), which took
    /// the copper of every layer; empty on a board with no pour to fill.
    unresolved_pockets: Vec<Uuid>,
}

impl ZoneFills {
    /// The pockets that took the copper of every layer because the stack
    /// cannot place their depth (#3206), in board order.
    pub fn unresolved_pockets(&self) -> &[Uuid] {
        &self.unresolved_pockets
    }

    /// Why the pour at `index` of `PcbBoard::zones` has no fill; `None`
    /// when it has one or is no pour.
    pub fn unfilled(&self, index: usize) -> Option<Unfilled> {
        self.unfilled
            .iter()
            .find(|(at, _, _)| *at == index)
            .map(|(_, _, why)| *why)
    }

    /// Every pour with no fill: its index, id and why.
    pub fn unfilled_pours(&self) -> &[(usize, Uuid, Unfilled)] {
        &self.unfilled
    }

    /// Every pour whose fill could not be computed, in board order; a pour
    /// whose fill computed and holds no copper is not one.
    pub fn failed_fills(&self) -> Vec<FailedFill> {
        (self.unfilled.iter())
            .filter(|(_, _, why)| why.is_failure())
            .map(|&(_, zone, why)| FailedFill { zone, why })
            .collect()
    }

    /// The fill of the zone at `index` of `PcbBoard::zones`, if it is a
    /// pour that could be filled.
    pub fn of(&self, index: usize) -> Option<&ZoneFill> {
        self.fills
            .binary_search_by_key(&index, |f| f.index)
            .ok()
            .map(|i| &self.fills[i])
    }

    pub fn iter(&self) -> impl Iterator<Item = &ZoneFill> {
        self.fills.iter()
    }

    pub fn is_empty(&self) -> bool {
        self.fills.is_empty()
    }
}

/// The fill of every pour of `board`. A shelved or unfilled pour, a pour on
/// no copper layer, or one with an outline, clearance or hatch the geometry
/// cannot hold, has no fill and clears nothing; [`ZoneFills::unfilled`] says
/// which of the last five it is (a shelved pour is left out on purpose and is
/// not listed).
pub fn zone_fills(board: &PcbBoard) -> ZoneFills {
    fill_in_order(board, pour_fill_order(board), true)
}

/// The fills of the pours of `nets` (#3498), each as [`zone_fills`] gives
/// it: only the pours up to the last of those nets in the fill order are
/// filled, since a pour is cut by the pours filled before it. Pockets are
/// not resolved.
pub fn zone_fills_of_nets(board: &PcbBoard, nets: &BTreeSet<u32>) -> ZoneFills {
    let mut order = pour_fill_order(board);
    let last = order
        .iter()
        .rposition(|&index| nets.contains(&board.zones[index].net));
    order.truncate(last.map_or(0, |at| at + 1));
    fill_in_order(board, order, false)
}

/// The fills of the pours `order` names, in that order.
fn fill_in_order(board: &PcbBoard, order: Vec<usize>, pockets: bool) -> ZoneFills {
    fill_keeping(board, order, pockets, |_| None)
}

/// [`fill_in_order`], but a pour `kept` has a result for takes that result
/// and is not filled again (`refill`, #3957).
fn fill_keeping(
    board: &PcbBoard,
    order: Vec<usize>,
    pockets: bool,
    kept: impl Fn(usize) -> Option<Result<ZoneFill, Unfilled>>,
) -> ZoneFills {
    let inside = board_area(board);
    let grown = GrownFills::default();
    let mut fills: Vec<ZoneFill> = Vec::with_capacity(order.len());
    let mut unfilled = Vec::new();
    for index in order {
        let zone = &board.zones[index];
        if let Some(result) = kept(index) {
            match result {
                Ok(fill) => fills.push(fill),
                Err(why) => unfilled.push((index, zone.uuid, why)),
            }
            continue;
        }
        if zone.is_unfilled_pour() {
            unfilled.push((index, zone.uuid, Unfilled::UntilRepour));
            continue;
        }
        match fill_pour(board, index, zone, &fills, &grown, inside.as_deref()) {
            Ok(fill) => fills.push(fill),
            Err(why) => unfilled.push((index, zone.uuid, why)),
        }
    }
    fills.sort_by_key(|fill| fill.index);
    unfilled.sort_by_key(|(index, _, _)| *index);
    let unresolved_pockets = if fills.is_empty() || !pockets {
        Vec::new()
    } else {
        crate::pocket_copper::unresolved_pockets(board)
    };
    ZoneFills {
        fills,
        unfilled,
        unresolved_pockets,
    }
}

/// The pours of `board` in the order they fill, as indices of
/// `PcbBoard::zones`: a higher `Zone::priority` first, then board order. A
/// shelved pour does not fill and is left out; an unfilled pour keeps its
/// place but [`zone_fills`] does not fill it. The Polygon Manager's Order
/// column reads it (mockup row 178).
pub fn pour_fill_order(board: &PcbBoard) -> Vec<usize> {
    let mut order: Vec<(usize, &Zone)> = board
        .zones
        .iter()
        .enumerate()
        .filter(|(_, zone)| zone.is_pour() && !zone.is_shelved_pour())
        .collect();
    order.sort_by_key(|(index, zone)| (Reverse(zone.priority), *index));
    order.into_iter().map(|(index, _)| index).collect()
}

/// The copper area a zone's outline and usable holes enclose; `None` for an
/// outline or a usable hole the geometry cannot hold. A usable hole lies
/// inside the outline, so it converts whenever the outline does; were one
/// not to, the zone is refused, never filled over the hole (#4211).
pub fn zone_area(zone: &Zone) -> Option<Polygon> {
    let outer = ring_nm(&zone.outline)?;
    let holes = zone
        .usable_holes()
        .into_iter()
        .map(|i| ring_nm(&zone.holes[i]))
        .collect::<Option<Vec<_>>>()?;
    Some(Polygon::new(outer, holes))
}

/// The area the board outline encloses less the through cutouts, the
/// sketch's and the placed parts' (#3201); `None` for a board with no
/// outline (or one the geometry cannot hold), whose pours are not clipped.
fn board_area(board: &PcbBoard) -> Option<Vec<Polygon>> {
    let outline = ring_nm(&board.outline).filter(|r| r.len() >= 3)?;
    let cutouts: Vec<Polygon> = board
        .cutouts()
        .iter()
        .filter(|cutout| cutout.through)
        .filter_map(|cutout| ring_nm(&cutout.boundary).filter(|r| r.len() >= 3))
        .map(|ring| Polygon::new(ring, Vec::new()))
        .collect();
    Some(difference(&[Polygon::new(outline, Vec::new())], &cutouts))
}

fn fill_pour(
    board: &PcbBoard,
    index: usize,
    zone: &Zone,
    earlier: &[ZoneFill],
    grown: &GrownFills,
    inside: Option<&[Polygon]>,
) -> Result<ZoneFill, Unfilled> {
    let layers = layer_mask(std::iter::once(zone.layer.as_str()));
    if layers == 0 {
        return Err(Unfilled::NoCopperLayer);
    }
    let area = zone_area(zone)
        .filter(|a| a.outer.len() >= 3)
        .ok_or(Unfilled::Outline)?;
    let clearance = mm_to_nm(zone.pour_clearance_mm(board), "zone.clearance")
        .map_err(|_| Unfilled::Clearance)?;
    let reach = area.bounds().ok_or(Unfilled::Outline)?.inflate(clearance);
    let area = match zone.pour_corner_shape() {
        Some((corners, size)) => {
            let size = mm_to_nm(size, "zone.corner_size").map_err(|_| Unfilled::Outline)?;
            shape::shaped_area(&area, corners, size)
        }
        None => vec![area],
    };
    let obstacles = Obstacles {
        board,
        zone,
        layers,
        clearance,
        reach,
        earlier,
        grown,
    }
    .collect();
    let mut open = difference(&area, &obstacles);
    if let Some(inside) = inside {
        open = intersection(&open, inside);
    }
    // Spokes stay inside the copper the pour may hold, so they keep every
    // clearance; they join after the thin parts go, so a spoke narrower than
    // `min_thickness` stays.
    let reliefs = relief::reliefs(board, zone, layers, reach);
    let (mut pieces, spokes) = if reliefs.spokes.is_empty() {
        (open, Vec::new())
    } else {
        let spokes = intersection(&reliefs.spokes, &open);
        (difference(&open, &reliefs.clear), spokes)
    };
    if let Ok(min) = mm_to_nm(zone.min_thickness, "zone.min_thickness")
        && min > 1
    {
        pieces = without_thin_parts(&pieces, min);
    }
    // The hatch comes before the spokes, so a spoke stays solid copper.
    if let Some(hatch) = zone.pour_hatch() {
        pieces = shape::hatched(&pieces, hatch).map_err(|_| Unfilled::Hatch)?;
    }
    let pieces = relief::joined(pieces, &spokes);
    let (pieces, islands_removed) = islands::drop_islands(board, zone, layers, pieces);
    Ok(ZoneFill {
        zone: zone.uuid,
        index,
        net: zone.net,
        layers,
        pieces,
        islands_removed,
    })
}

/// `pieces` less every part narrower than `width`: shrunk by half of it and
/// grown back. The grown corners lie on or inside the arcs they stand for,
/// so the result never reaches past the pieces.
fn without_thin_parts(pieces: &[Polygon], width: i64) -> Vec<Polygon> {
    let half = width / 2;
    let opened = offset(&offset(pieces, -half), half);
    intersection(&opened, pieces)
}

/// A ring of board points in nm; `None` when a point is beyond what the
/// geometry holds.
fn ring_nm(points: &[signex_types::pcb::Point]) -> Option<Vec<PointNm>> {
    points
        .iter()
        .map(|&p| PointNm::from_mm(p, "zone.outline"))
        .collect::<Result<Vec<_>, _>>()
        .ok()
}

#[cfg(test)]
#[path = "zone_fill_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "zone_fill_rings_tests.rs"]
mod rings_tests;
