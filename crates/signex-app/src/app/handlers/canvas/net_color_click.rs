//! The net under a point on the active sheet: what a net-colour pen click and
//! the headless `color_net` command both colour.

use super::super::super::*;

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
pub(crate) fn wire_at(
    sheet: &signex_types::schematic::SchematicSheet,
    x: f64,
    y: f64,
) -> Option<uuid::Uuid> {
    sheet.wires.iter().find_map(|w| {
        point_on_segment(x, y, w.start.x, w.start.y, w.end.x, w.end.y).then_some(w.uuid)
    })
}

#[cfg(test)]
thread_local! {
    /// Test probe: how many point-on-wire tests [`wires_through`] ran on
    /// this thread.
    pub(crate) static WIRES_THROUGH_TESTS: std::cell::Cell<usize> =
        const { std::cell::Cell::new(0) };
}

/// Edge of the grid cells [`wires_through`] buckets its points in, in mm.
const POINT_CELL_MM: f64 = 10.0;

fn point_cell(v: f64) -> i64 {
    (v / POINT_CELL_MM).floor() as i64
}

/// [`wire_at`] for each of `points`: the first wire of `sheet`, in sheet
/// order, that passes through it. One pass over the wires, each tested
/// against the points in the grid cells it crosses, instead of a scan of
/// every wire for every point (#3740).
pub(crate) fn wires_through(
    sheet: &signex_types::schematic::SchematicSheet,
    points: &[signex_types::schematic::Point],
) -> Vec<Option<uuid::Uuid>> {
    let mut cells: std::collections::HashMap<(i64, i64), Vec<usize>> =
        std::collections::HashMap::new();
    for (i, p) in points.iter().enumerate() {
        let cell = (point_cell(p.x), point_cell(p.y));
        cells.entry(cell).or_default().push(i);
    }
    let mut found: Vec<Option<uuid::Uuid>> = vec![None; points.len()];
    let mut open = points.len();
    // Wider than the tolerance, so rounding never drops a point at the edge.
    let margin = 2.0 * PEN_TOLERANCE_MM;
    for wire in &sheet.wires {
        if open == 0 {
            break;
        }
        let (a, b) = (wire.start, wire.end);
        let lo = (
            point_cell(a.x.min(b.x) - margin),
            point_cell(a.y.min(b.y) - margin),
        );
        let hi = (
            point_cell(a.x.max(b.x) + margin),
            point_cell(a.y.max(b.y) + margin),
        );
        let span = (hi.0.saturating_sub(lo.0).saturating_add(1))
            .saturating_mul(hi.1.saturating_sub(lo.1).saturating_add(1));
        let mut test = |i: usize| {
            if found[i].is_some() {
                return;
            }
            #[cfg(test)]
            WIRES_THROUGH_TESTS.with(|n| n.set(n.get() + 1));
            let p = points[i];
            if point_on_segment(p.x, p.y, a.x, a.y, b.x, b.y) {
                found[i] = Some(wire.uuid);
                open -= 1;
            }
        };
        if span > 0 && (span as usize) <= cells.len() {
            for cx in lo.0..=hi.0 {
                for near in (lo.1..=hi.1).filter_map(|cy| cells.get(&(cx, cy))) {
                    near.iter().for_each(|&i| test(i));
                }
            }
        } else {
            // A wire across more cells than hold points: test them all.
            (0..points.len()).for_each(&mut test);
        }
    }
    found
}

/// The wires and junctions of the net whose wire passes through (`x`, `y`)
/// on `sheet`; empty when no wire is there. Net membership comes from the
/// connectivity core (`signex_net::flood_net_elements`), the one build_netlist
/// and ERC read.
pub(crate) fn net_elements_in(
    sheet: &signex_types::schematic::SchematicSheet,
    x: f64,
    y: f64,
) -> Vec<uuid::Uuid> {
    wire_at(sheet, x, y)
        .and_then(|wire| signex_net::flood_net_elements(sheet, wire))
        .map(|f| f.wires.into_iter().chain(f.junctions).collect())
        .unwrap_or_default()
}

impl Signex {
    /// The net under (`hit_x`, `hit_y`) on the active sheet, see
    /// [`net_elements_in`].
    pub(crate) fn net_elements_at(&self, hit_x: f64, hit_y: f64) -> Vec<uuid::Uuid> {
        net_elements_at(self, hit_x, hit_y)
    }
}

fn net_elements_at(app: &Signex, hit_x: f64, hit_y: f64) -> Vec<uuid::Uuid> {
    app.active_render_snapshot()
        .map(|snapshot| net_elements_in(snapshot, hit_x, hit_y))
        .unwrap_or_default()
}
