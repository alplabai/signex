//! The length a net runs inside its vias (#3462): a via counts the barrel
//! between the outermost copper layers its net's tracks and copper arcs leave
//! it on, measured from copper centre to copper centre in the board's stack (stored, or the
//! one it shows). Length Matching adds it to the routed length, so a member
//! is measured through its vias. See `docs/PCB_LENGTH_MATCHING.md`.

use signex_types::pcb::{PcbBoard, Point, Via};

use crate::copper::{layer_bit, via_layers, via_removed_layers};
use crate::net_length::net_routed_length_mm;
use crate::pocket_copper::{copper_spans, shown_stack};
use crate::units::{PointNm, mm_to_nm, nm_to_mm};

/// The barrel length of `via` in nm: from the centre of the topmost to the
/// centre of the bottommost copper layer a track or copper arc of its net
/// ends on inside it; 0 when they meet it on fewer than two layers. On a
/// layer whose ring was removed (#3499) an end must be inside the drill.
/// `centres` holds each copper layer's [`layer_bit`] and centre depth, mm.
fn barrel_nm(board: &PcbBoard, via: &Via, centres: &[(u32, f64)]) -> i64 {
    let Ok(at) = PointNm::from_mm(via.position, "via position") else {
        return 0;
    };
    let squared = |mm: f64| {
        let radius = mm_to_nm(mm.max(0.0) / 2.0, "via size").unwrap_or(0);
        i128::from(radius) * i128::from(radius)
    };
    let (ring, barrel) = (squared(via.diameter), squared(via.drill));
    let removed = via_removed_layers(via);
    // A blind or micro via reaches every copper layer between the ones it names.
    let spans = via_layers(via);
    let inside = |bit: u32, p: Point| {
        let reach = if removed & (1 << bit) != 0 {
            barrel
        } else {
            ring
        };
        PointNm::from_mm(p, "track end").is_ok_and(|p| p.distance_sq(at) <= reach)
    };
    // Tracks and copper arcs both count, as in the routed length.
    let tracks = board
        .segments
        .iter()
        .filter(|s| s.net == via.net)
        .map(|s| (s.pcb_layer(), s.start, s.end));
    let arcs = board
        .free
        .arcs
        .iter()
        .filter(|a| a.net == via.net)
        .map(|a| (a.pcb_layer(), a.start, a.end));
    let depths: Vec<f64> = tracks
        .chain(arcs)
        .filter_map(|(layer, start, end)| Some((layer_bit(layer?.copper()?), start, end)))
        .filter(|&(bit, start, end)| inside(bit, start) || inside(bit, end))
        .map(|(bit, _, _)| bit)
        .filter(|bit| spans & (1 << bit) != 0)
        .filter_map(|bit| centres.iter().find(|(b, _)| *b == bit).map(|(_, d)| *d))
        .collect();
    let top = depths.iter().copied().fold(f64::INFINITY, f64::min);
    let bottom = depths.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if bottom > top {
        mm_to_nm(bottom - top, "via barrel").unwrap_or(0)
    } else {
        0
    }
}

/// The barrels of net `net`'s vias added up, in mm; 0 when the stack
/// cannot place its copper layers (a copper or dielectric row with no
/// thickness) or for net 0.
pub fn net_via_barrels_mm(board: &PcbBoard, net: u32) -> f64 {
    if net == 0 {
        return 0.0;
    }
    let stack = shown_stack(board);
    let Some((spans, _)) = copper_spans(&stack) else {
        return 0.0;
    };
    let centres: Vec<(u32, f64)> = spans
        .iter()
        .map(|s| (s.bit, (s.top + s.bottom) / 2.0))
        .collect();
    let total: i64 = board
        .vias
        .iter()
        .filter(|v| v.net == net)
        .map(|v| barrel_nm(board, v, &centres))
        .sum();
    nm_to_mm(total)
}

/// Whether [`net_via_barrels_mm`] measures net `net`'s vias: it has none,
/// or the board's stack can place its copper layers. `false` means the
/// barrels count as 0 mm for want of a stack, not because they are short.
pub fn net_via_barrels_measurable(board: &PcbBoard, net: u32) -> bool {
    net == 0
        || !board.vias.iter().any(|v| v.net == net)
        || copper_spans(&shown_stack(board)).is_some()
}

/// The length Length Matching reads for net `net`, in mm: its routed
/// length ([`net_routed_length_mm`]) plus its via barrels. `None` where
/// the routed length is `None`.
pub fn net_matched_length_mm(board: &PcbBoard, net: u32) -> Option<f64> {
    let routed = net_routed_length_mm(board, net)?;
    let barrels = net_via_barrels_mm(board, net);
    let sum = mm_to_nm(routed, "routed length").ok()? + mm_to_nm(barrels, "via barrels").ok()?;
    Some(nm_to_mm(sum))
}

#[cfg(test)]
#[path = "via_barrel_tests.rs"]
mod tests;
