//! Square and Flat ends (#2575) in the fabrication images: a stroke that
//! does not end Round is written as its pieces
//! (`signex_types::pcb_end_cap::stroke_pieces`), each square-ended piece a
//! filled rectangle (a Gerber region, an ODB++ surface, an IPC-2581
//! contour) and each bend a round-pen dot, so the copper made is the copper
//! drawn and checked. A Round stroke keeps its one round-pen path.

use pcb_geom::{GeomError, PointNm, nm_to_mm};
use signex_types::pcb::Point;
use signex_types::pcb_end_cap::{EndCap, stroke_pieces};

use super::marks::{Attributes, Function, Mark, Step, doubled_area};

/// The marks of a stroke `width` nm wide along `points` (model mm, placed
/// by `to_fab`) that ends in `cap`, not Round.
pub(super) fn capped_marks(
    points: &[Point],
    width: i64,
    cap: EndCap,
    function: Function,
    attributes: &Attributes,
    to_fab: &dyn Fn(Point) -> Result<PointNm, GeomError>,
) -> Result<Vec<Mark>, GeomError> {
    stroke_pieces(points, nm_to_mm(width), cap)
        .into_iter()
        .map(|piece| {
            let (a, b) = (to_fab(piece.a)?, to_fab(piece.b)?);
            Ok(if piece.is_round {
                Mark::Stroke {
                    width,
                    function,
                    start: a,
                    steps: vec![Step::Line(b)],
                    attributes: attributes.clone(),
                }
            } else {
                Mark::Region {
                    outline: bar(a, b, width / 2),
                    holes: Vec::new(),
                    attributes: attributes.clone(),
                }
            })
        })
        .collect()
}

/// The counter-clockwise rectangle from `a` to `b`, `half` nm either side.
fn bar(a: PointNm, b: PointNm, half: i64) -> Vec<PointNm> {
    let (dx, dy) = ((b.x - a.x) as f64, (b.y - a.y) as f64);
    let length = dx.hypot(dy);
    let (nx, ny) = if length > 0.0 {
        (-dy / length * half as f64, dx / length * half as f64)
    } else {
        (0.0, half as f64)
    };
    let n = PointNm::new(nx.round() as i64, ny.round() as i64);
    let mut ring = vec![a.minus(n), b.minus(n), b.plus(n), a.plus(n)];
    if doubled_area(&ring) < 0 {
        ring.reverse();
    }
    ring
}
