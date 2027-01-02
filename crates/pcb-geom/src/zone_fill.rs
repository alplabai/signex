//! Polygon pour fills (#2216): the copper a pour holds.
//!
//! A pour's fill is its outline less its holes, less the copper of every
//! other net on its layer grown by the pour's clearance, less the keepouts
//! that keep pours off that layer and the pockets that cut into it (#3206,
//! `crate::pocket_copper`), inside the board outline, kept the board outline
//! clearance a caller gives from it and its cutouts (#4299, `edge`). Copper of the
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
//! islands are dropped (`shape`). A pour that holds its source file's fill
//! (`Zone::source_fill`, #4540) fills with that copper as it is (`source`).
//! Rules and what is not modelled: `docs/PCB_TOOLS.md`, "Polygon Pour".

mod affected;
mod changes;
mod edge;
mod islands;
mod laid_on;
mod nearby;
mod obstacles;
mod plan;
mod refill;
mod relief;
mod shape;
mod source;
mod splice;

pub use affected::zones_affected_by;
pub use edge::EdgeGaps;
pub use plan::{FillPlan, MissingFills};
pub use refill::{
    zone_fills_after, zone_fills_after_keeping_edges, zone_fills_after_keeping_edges_on,
    zone_fills_after_on,
};
pub use shape::shaped_outline_mm;
pub use source::source_fills_touched;

use std::cmp::Reverse;
use std::collections::BTreeSet;

use signex_types::pcb::{PcbBoard, Zone};
use uuid::Uuid;

use crate::copper::layer_mask;
use crate::region::{Polygon, difference, intersection, offset};
use crate::units::{PointNm, mm_to_nm};
use obstacles::{GrownByLayer, GrownFills, Obstacles};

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
    /// The islands the pour's island rules dropped: no copper, but what a
    /// refill near a change starts from (#4139).
    pub islands: Vec<Polygon>,
    /// The copper before the island rules, when they trimmed a piece (a
    /// small island a spoke joined to a larger one, #4558); empty when
    /// `pieces` and `islands` make it up. A refill starts from it.
    pub joined: Vec<Polygon>,
}

impl ZoneFill {
    /// The copper a refill near a change starts from: the pour's copper
    /// with its spokes, before the island rules.
    fn refill_base(&self) -> Vec<&Polygon> {
        if self.joined.is_empty() {
            self.pieces.iter().chain(&self.islands).collect()
        } else {
            self.joined.iter().collect()
        }
    }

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
    /// The pours whose fill is the copper their source file stored (#4540),
    /// in board order.
    source_fills: Vec<Uuid>,
    /// The pockets whose depth the stack cannot place (#3206), which took
    /// the copper of every layer; empty on a board with no pour to fill.
    unresolved_pockets: Vec<Uuid>,
    /// What a refill of these starts from beside them (#4136).
    grown: GrownByLayer,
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

    /// The pours whose fill is the copper their source file stored, not
    /// poured here (#4540, `Zone::source_fill`), in board order.
    pub fn source_fills(&self) -> &[Uuid] {
        &self.source_fills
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
    FillPlan::new(board).fill_here()
}

/// [`zone_fills`] for a file drawn from the board: the same copper, its
/// rings in the order the polygon library gives and not the one a refill
/// needs (#4139), so an unchanged board is written with the bytes it had.
pub fn zone_fills_for_output(board: &PcbBoard) -> ZoneFills {
    FillPlan::new(board).left_as_made().fill_here()
}

/// [`zone_fills`] with each pour kept the board outline clearance `gaps`
/// gives it from the outline and the through cutouts (#4299).
pub fn zone_fills_keeping_edges(board: &PcbBoard, gaps: &EdgeGaps) -> ZoneFills {
    FillPlan::new(board)
        .with_edge_gaps(gaps.clone())
        .fill_here()
}

/// [`zone_fills_for_output`] with the edge gaps of
/// [`zone_fills_keeping_edges`].
pub fn zone_fills_for_output_keeping_edges(board: &PcbBoard, gaps: &EdgeGaps) -> ZoneFills {
    (FillPlan::new(board).left_as_made())
        .with_edge_gaps(gaps.clone())
        .fill_here()
}

/// The fills of the pours of `nets` (#3498), each as [`zone_fills`] gives
/// it: only the pours up to the last of those nets in the fill order are
/// filled, since a pour is cut by the pours filled before it. Pockets are
/// not resolved.
pub fn zone_fills_of_nets(board: &PcbBoard, nets: &BTreeSet<u32>) -> ZoneFills {
    zone_fills_of_nets_keeping_edges(board, nets, &EdgeGaps::none())
}

/// [`zone_fills_of_nets`] with each pour kept the board outline clearance
/// `gaps` gives it (#4382): the island check of loop removal reads the
/// copper the board shows.
pub fn zone_fills_of_nets_keeping_edges(
    board: &PcbBoard,
    nets: &BTreeSet<u32>,
    gaps: &EdgeGaps,
) -> ZoneFills {
    let mut order = pour_fill_order(board);
    let last = order
        .iter()
        .rposition(|&index| nets.contains(&board.zones[index].net));
    order.truncate(last.map_or(0, |at| at + 1));
    FillPlan::of(board, order, false)
        .with_edge_gaps(gaps.clone())
        .fill_here()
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

/// The area a zone's outline and usable holes hold, as picking and the
/// checks read it ([`zone_area`] through
/// [`drawn_or_normalised`](crate::region::drawn_or_normalised)): a plain
/// outline as drawn, a self-crossing one as all it encloses, its holes left
/// open, none for an outline with no area. `None` as [`zone_area`]. A
/// keepout zone keeps copper out of this area only (#4345).
pub fn zone_area_pieces(zone: &Zone) -> Option<Vec<Polygon>> {
    zone_area(zone).map(crate::region::drawn_or_normalised)
}

/// The area the board outline encloses less the through cutouts, the
/// sketch's and the placed parts' (#3201), with no edge gap; `None` for a
/// board with no outline (or one the geometry cannot hold), whose pours are
/// not clipped.
fn board_area(board: &PcbBoard) -> Option<Vec<Polygon>> {
    edge::kept_area(board, 0, 0)
}

/// One pour of a board and the fills made before its own.
#[derive(Clone, Copy)]
struct PourRun<'a> {
    board: &'a PcbBoard,
    index: usize,
    zone: &'a Zone,
    earlier: &'a [&'a ZoneFill],
    grown: &'a GrownFills,
}

/// What a pour's copper is cut from: its area, what it keeps clear of, and
/// its reliefs.
struct Cut {
    area: Vec<Polygon>,
    obstacles: Vec<Polygon>,
    reliefs: relief::Reliefs,
}

impl PourRun<'_> {
    fn layers(&self) -> u32 {
        layer_mask(std::iter::once(self.zone.layer.as_str()))
    }

    fn cut(&self) -> Result<Cut, Unfilled> {
        let (board, zone, layers) = (self.board, self.zone, self.layers());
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
            earlier: self.earlier,
            grown: self.grown,
        }
        .collect();
        Ok(Cut {
            area,
            obstacles,
            reliefs: relief::reliefs(board, zone, layers, reach),
        })
    }
}

impl Cut {
    /// The copper the cut leaves of `zone`, islands too, in the order of
    /// [`splice::ordered`].
    fn copper(&self, zone: &Zone, inside: Option<&[Polygon]>) -> Result<Vec<Polygon>, Unfilled> {
        self.copper_as_made(zone, inside).map(splice::ordered)
    }

    /// [`Self::copper`] in the order the polygon library gives.
    fn copper_as_made(
        &self,
        zone: &Zone,
        inside: Option<&[Polygon]>,
    ) -> Result<Vec<Polygon>, Unfilled> {
        let mut open = difference(&self.area, &self.obstacles);
        if let Some(inside) = inside {
            open = intersection(&open, inside);
        }
        // Spokes stay inside the copper the pour may hold, so they keep every
        // clearance; they join after the thin parts go, so a spoke narrower
        // than `min_thickness` stays.
        let (mut pieces, spokes) = if self.reliefs.spokes.is_empty() {
            (open, Vec::new())
        } else {
            let spokes = intersection(&self.reliefs.spokes, &open);
            (difference(&open, &self.reliefs.clear), spokes)
        };
        let min = thinnest(zone);
        if min > 1 {
            pieces = without_thin_parts(&pieces, min);
        }
        // The hatch comes before the spokes, so a spoke stays solid copper.
        if let Some(hatch) = zone.pour_hatch() {
            pieces = shape::hatched(&pieces, hatch).map_err(|_| Unfilled::Hatch)?;
        }
        Ok(relief::joined(pieces, &spokes))
    }
}

/// The width under which `zone`'s copper is left out, nm; 0 for none: the
/// wider of the minimum thickness and the neck width (#4371). Both are an
/// opening of the pieces ([`without_thin_parts`]) before islands are
/// dropped, so one opening by the wider of them does both.
fn thinnest(zone: &Zone) -> i64 {
    let thickness = mm_to_nm(zone.min_thickness, "zone.min_thickness").map_or(0, |min| min.max(0));
    let neck = zone
        .pour_neck_width_mm()
        .and_then(|mm| mm_to_nm(mm, "zone.neck_width").ok())
        .unwrap_or(0);
    thickness.max(neck)
}

/// The fill of the pour of `run`. From `was`, the pour on an earlier version
/// of the board with its fill there, the copper is made again only near what
/// changed, where that can be done (#4139); the fill is the same. `as_made`
/// leaves a fill in full in the order of [`Cut::copper_as_made`].
fn fill_pour(
    run: PourRun<'_>,
    inside: Option<&[Polygon]>,
    was: Option<(PourRun<'_>, &ZoneFill)>,
    as_made: bool,
) -> Result<ZoneFill, Unfilled> {
    let zone = run.zone;
    let cut = run.cut()?;
    let near = was.and_then(|(was, fill)| {
        if was.zone != zone {
            return None;
        }
        nearby::copper_after(zone, &fill.refill_base(), &was.cut().ok()?, &cut, inside)
    });
    let copper = match near {
        Some(copper) => copper,
        None if as_made => cut.copper_as_made(zone, inside)?,
        None => cut.copper(zone, inside)?,
    };
    let layers = run.layers();
    let kept = islands::drop_islands(run.board, zone, layers, copper, &cut.reliefs);
    Ok(ZoneFill {
        zone: zone.uuid,
        index: run.index,
        net: zone.net,
        layers,
        pieces: kept.pieces,
        islands: kept.islands,
        joined: kept.joined,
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
