//! Thermal relief spokes (#2580, #2593): a pour keeps each relieved pad of
//! its net on its layer clear by an air gap and joins it through spokes. The
//! pour's Thermal Relief switch or the pad's connect style (#4559) says which
//! pads are relieved, and the pad's own values win over the pour's
//! (`Zone::pour_relief`). A plated pad is relieved only on the layers
//! where it has a land (#4518). Rules: `docs/PCB_TOOLS.md`, "Thermal
//! relief".

use std::collections::HashMap;

use signex_types::pad_thermal::Relief;
use signex_types::pcb::{Footprint, Pad, PadType, PcbBoard, Zone};
use signex_types::pcb_free::free_pad_frame;

use crate::bare_hole::landless_layers;
use crate::copper::{pad_pieces, pieces_on};
use crate::rect::RectNm;
use crate::region::{Polygon, intersection, union};
use crate::transform::{pad_world_center, pad_world_rotation_deg, rotate, sin_cos_deg};
use crate::units::{PointNm, mm_to_nm};

/// Points per quarter turn of a round air gap ring.
const RING_ARC_STEPS: usize = 8;

/// What a pour's relief does round the pads of its net.
#[derive(Debug, Default)]
pub(super) struct Reliefs {
    /// Each relieved pad grown by its air gap, a rectangle's corners kept
    /// square: the fill keeps clear of it.
    pub clear: Vec<Polygon>,
    /// The spokes, each from its pad's centre across the gap and a spoke
    /// width into the fill.
    pub spokes: Vec<Polygon>,
}

/// The reliefs of `zone`'s pads on `layers` that can reach the fill; none
/// for a pad the pour joins solidly, and none at all for a zone that has no
/// net or is no pour.
pub(super) fn reliefs(board: &PcbBoard, zone: &Zone, layers: u32, reach: RectNm) -> Reliefs {
    let mut out = Reliefs::default();
    if zone.net == 0 || !zone.is_pour() {
        return out;
    }
    let frame = free_pad_frame();
    let pads = board
        .footprints
        .iter()
        .flat_map(|fp| fp.pads.iter().map(move |pad| (fp, pad)))
        .chain(board.free.pads.iter().map(|pad| (&frame, pad)));
    for (footprint, pad) in pads {
        let net = pad.net_number();
        if net != zone.net || pad.pad_type == PadType::NpThru {
            continue;
        }
        // Where the pad has no land its drill is cleared instead
        // (`obstacles`), so no spoke reaches into the hole.
        let landed = layers & !landless_layers(footprint, pad);
        if landed != 0
            && let Some(relief) = zone.pour_relief(&pad.thermal)
        {
            relieve(footprint, pad, relief, landed, reach, &mut out);
        }
    }
    out
}

/// Add `pad`'s air gap rings and spokes on `layers`; a pad the geometry
/// cannot place adds nothing.
fn relieve(
    footprint: &Footprint,
    pad: &Pad,
    relief: Relief,
    layers: u32,
    reach: RectNm,
    out: &mut Reliefs,
) {
    let (Ok(gap), Ok(width), Ok(center), Ok(turn), Ok(pieces)) = (
        mm_to_nm(relief.air_gap, "thermal air gap"),
        mm_to_nm(relief.spoke_width, "thermal spoke width"),
        pad_world_center(footprint, pad),
        pad_world_rotation_deg(footprint, pad),
        pad_pieces(footprint, pad),
    ) else {
        return;
    };
    for shape in pieces_on(pieces, layers) {
        // The gap is the pad's pour clearance, so a rectangle's corners
        // stay square, as the clearance's do (#4578).
        let ring = Polygon::new(
            shape.inflated_square(gap).covering_ring(RING_ARC_STEPS),
            Vec::new(),
        );
        if !ring.bounds().is_some_and(|b| b.intersects(&reach)) {
            continue;
        }
        let across = ring
            .outer
            .iter()
            .map(|p| (p.distance_sq(center) as f64).sqrt().ceil() as i64)
            .max()
            .unwrap_or(0);
        let length = across + width;
        for k in 0..relief.spokes {
            let angle = turn + 360.0 * f64::from(k) / f64::from(relief.spokes);
            out.spokes.push(spoke(center, length, width, angle));
        }
        out.clear.push(ring);
    }
}

/// A spoke `width` wide from `center` out to `length`, turned `angle_deg`
/// counter-clockwise from the board's x axis.
fn spoke(center: PointNm, length: i64, width: i64, angle_deg: f64) -> Polygon {
    let (sin, cos) = sin_cos_deg(angle_deg);
    let half = width / 2;
    let corners = [
        PointNm::new(0, -half),
        PointNm::new(length, -half),
        PointNm::new(length, half),
        PointNm::new(0, half),
    ];
    let ring = corners
        .iter()
        .map(|&c| center.plus(rotate(c, sin, cos)))
        .collect();
    Polygon::new(ring, Vec::new())
}

/// `fill` with `spokes` joined to it. A spoke that meets no fill (the
/// copper round its pad was cleared or thinned away) is left out, so no
/// stub stands alone in the gap.
pub(super) fn joined(fill: Vec<Polygon>, spokes: &[Polygon]) -> Vec<Polygon> {
    if spokes.is_empty() {
        return fill;
    }
    let boxes: Vec<Option<RectNm>> = fill.iter().map(Polygon::bounds).collect();
    let owners: HashMap<(PointNm, PointNm), &Polygon> = fill
        .iter()
        .flat_map(|f| edges(f).map(move |edge| (edge, f)))
        .collect();
    union(&fill, spokes)
        .into_iter()
        .filter(|piece| {
            // The fill piece whose edge `piece` has is the likely one to
            // meet it, so it is tried first (#4137). Only the overlay
            // decides: a sliver can share an edge and still round away.
            let likely = edges(piece).find_map(|edge| owners.get(&edge));
            likely.is_some_and(|f| overlap(piece, f)) || meets_fill(piece, &fill, &boxes)
        })
        .collect()
}

/// The edges of `polygon`'s rings, each in its ring's direction.
fn edges(polygon: &Polygon) -> impl Iterator<Item = (PointNm, PointNm)> + '_ {
    std::iter::once(&polygon.outer)
        .chain(&polygon.holes)
        .flat_map(|ring| (0..ring.len()).map(|i| (ring[i], ring[(i + 1) % ring.len()])))
}

/// Whether `a` and `b` share copper.
pub(super) fn overlap(a: &Polygon, b: &Polygon) -> bool {
    !intersection(std::slice::from_ref(a), std::slice::from_ref(b)).is_empty()
}

/// Whether `piece` and `fill` overlap, as `intersection(piece, fill)` not
/// being empty. The overlay reads `fill` with the NonZero rule, so `fill`
/// is the set union of its pieces and `piece ∩ fill` is the union of
/// `piece ∩ f` over them: it is tried one fill piece at a time, and only
/// those whose box meets the piece's. One overlay of each piece with the
/// whole fill of a big plane was most of that plane's fill time (#3946).
fn meets_fill(piece: &Polygon, fill: &[Polygon], boxes: &[Option<RectNm>]) -> bool {
    let Some(reach) = piece.bounds() else {
        return !intersection(std::slice::from_ref(piece), fill).is_empty();
    };
    fill.iter()
        .zip(boxes)
        .filter(|(_, b)| b.is_none_or(|b| b.intersects(&reach)))
        .any(|(f, _)| overlap(piece, f))
}

#[cfg(test)]
#[path = "relief_tests.rs"]
mod tests;
