//! Which wire of a sheet passes through a point.

use signex_types::schematic::SchematicSheet;
use uuid::Uuid;

/// How near a wire a point must be to sit on it, in mm.
pub(crate) const PEN_TOLERANCE_MM: f64 = 0.05;

/// Is (`px`, `py`) within [`PEN_TOLERANCE_MM`] of the segment
/// (`ax`, `ay`)-(`bx`, `by`)?
pub(crate) fn point_on_segment(px: f64, py: f64, ax: f64, ay: f64, bx: f64, by: f64) -> bool {
    let dx = bx - ax;
    let dy = by - ay;
    let len2 = dx * dx + dy * dy;
    let t = if len2 == 0.0 {
        0.0
    } else {
        (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0)
    };
    let (cx, cy) = (ax + t * dx, ay + t * dy);
    let (ddx, ddy) = (px - cx, py - cy);
    (ddx * ddx + ddy * ddy).sqrt() < PEN_TOLERANCE_MM
}

/// The wire of `sheet` that passes through (`x`, `y`). The test is strict
/// (a wire directly under the pen): the general `hit_test` has a 1.5 mm
/// tolerance, so parallel wires on adjacent grid points could each register.
pub(crate) fn wire_at(sheet: &SchematicSheet, x: f64, y: f64) -> Option<Uuid> {
    sheet.wires.iter().find_map(|w| {
        point_on_segment(x, y, w.start.x, w.start.y, w.end.x, w.end.y).then_some(w.uuid)
    })
}
