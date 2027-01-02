//! Stored source fills against the rules a fill made here keeps (#4575): a
//! pour that holds its source file's fill (#4540) takes that copper as it
//! is, not cut by the keepouts or the unplated holes. Its copper is a solid
//! for the keepout check (`no_pours` and `no_copper`), and is held to the
//! pour's clearance from every unplated hole, a pad's drill and a board
//! sketch mounting hole, any net, as a fill made here clears them. A pour
//! filled here is not tested: its fill is cut to these rules.

use pcb_geom::{FillGap, ItemRef, PointNm, Shape, ZoneFills, mm_to_nm, pad_hole_shape};
use signex_types::pcb::{PadType, PcbBoard};
use uuid::Uuid;

use crate::pours::{PourCopper, pours};
use crate::solid_zones::Solid;
use crate::{Violation, ViolationKind};

/// The stored fills of `fills` as solids: each marked pour's copper, its
/// net and layers, named as the pour check names it.
pub(crate) fn solids(board: &PcbBoard, fills: &ZoneFills) -> Vec<Solid> {
    let stored = fills.source_fills();
    if stored.is_empty() {
        return Vec::new();
    }
    let marked = fills.iter().filter(|fill| stored.contains(&fill.zone));
    (pours(board, marked).into_iter())
        .map(|pour| Solid {
            item: pour.item,
            net: pour.fill.net,
            layers: pour.fill.layers,
            pieces: pour.fill.pieces.clone(),
        })
        .collect()
}

/// An unplated hole: the pad it is the drill of, if any, its net and its
/// shape through the board.
struct Hole {
    item: Option<(ItemRef, u32)>,
    shape: Shape,
}

/// The unplated holes of `board`: the drill of every unplated pad, free
/// pads in the board's own frame, and the sketch's unplated mounting holes.
fn holes(board: &PcbBoard) -> Vec<Hole> {
    let frame = signex_types::pcb_free::free_pad_frame();
    let placed = board.footprints.iter().flat_map(|footprint| {
        footprint.pads.iter().map(move |pad| {
            let item = ItemRef::Pad {
                footprint: footprint.uuid,
                pad: pad.uuid,
            };
            (footprint, pad, item)
        })
    });
    let free = (board.free.pads.iter()).map(|pad| (&frame, pad, ItemRef::FreePad(pad.uuid)));
    let mut out: Vec<Hole> = placed
        .chain(free)
        .filter(|(_, pad, _)| pad.pad_type == PadType::NpThru)
        .filter_map(|(footprint, pad, item)| {
            let shape = pad_hole_shape(footprint, pad).ok().flatten()?;
            let item = Some((item, pad.net_number()));
            Some(Hole { item, shape })
        })
        .collect();
    let sketch = board.sketch.iter().flat_map(|sketch| &sketch.holes);
    for hole in sketch.filter(|hole| !hole.plated) {
        let center = PointNm::from_mm(hole.position, "hole.position");
        let diameter = mm_to_nm(hole.drill, "hole.drill");
        if let (Ok(center), Ok(diameter)) = (center, diameter)
            && diameter != 0
        {
            let radius = diameter.abs() / 2;
            let shape = Shape::Disc { center, radius };
            out.push(Hole { item: None, shape });
        }
    }
    out
}

/// The findings of the stored fills among `pours` (the pours `marked`
/// lists, `ZoneFills::source_fills`) closer to an unplated hole than their
/// pour's clearance, or over it: one per hole and pour.
pub(crate) fn hole_violations(
    board: &PcbBoard,
    pours: &PourCopper<'_>,
    marked: &[Uuid],
) -> Vec<Violation> {
    let stored: Vec<usize> = (pours.pours.iter().enumerate())
        .filter(|(_, pour)| marked.contains(&pour.fill.zone))
        .map(|(at, _)| at)
        .collect();
    if stored.is_empty() {
        return Vec::new();
    }
    let reach = (stored.iter()).map(|&at| pours.pours[at].clearance).max();
    let reach = reach.unwrap_or(0);
    let mut found = Vec::new();
    let is_stored = |at: usize| stored.contains(&at);
    for hole in holes(board) {
        let gaps = (pours.index).near_shape(&hole.shape, u32::MAX, reach, is_stored);
        for gap in gaps {
            found.extend(finding(pours, &hole, &gap));
        }
    }
    found
}

/// The finding of `gap`, a stored fill near `hole`: `Clearance` at the
/// pour's clearance, measured 0 where the copper meets or covers the hole;
/// `None` when the gap keeps the clearance.
fn finding(pours: &PourCopper<'_>, hole: &Hole, gap: &FillGap) -> Option<Violation> {
    let pour = &pours.pours[gap.fill];
    let required = pour.clearance;
    let (measured, at) = if gap.touches {
        (0, gap.at)
    } else {
        let separation = gap.separation.filter(|s| s.is_under(required))?;
        // Rounding down can only land under the clearance here, never on it.
        let measured = separation.distance_nm().min(required - 1);
        (measured, separation.midpoint())
    };
    let zone = (pour.item, pour.fill.net);
    let (items, nets) = match hole.item {
        Some(pad) if pad.0 < zone.0 => (vec![pad.0, zone.0], (pad.1, zone.1)),
        Some(pad) => (vec![zone.0, pad.0], (zone.1, pad.1)),
        None => (vec![zone.0], (zone.1, zone.1)),
    };
    Some(Violation {
        kind: ViolationKind::Clearance,
        items,
        nets,
        layers: pour.fill.layers,
        at,
        measured_nm: measured,
        required_nm: required,
        keepout: None,
        rule: None,
        length_group: None,
        courtyard: None,
    })
}
