//! Where the board view looks for a difference (mockup row 193d): the
//! camera that frames its box. The camera is relative to the whole package
//! (`Camera`: zoom 1 fits it), and the canvas size is not known here, so
//! the zoom is the one that fits the box in the same share of a canvas of
//! the package's own proportions; a wider or taller canvas shows more.

use pcb_geom::PointNm;
use signex_gerber::Difference;

use crate::app::gerber_viewer::Camera;

/// The least span the view is zoomed to, in nm: a pin-sized difference
/// still shows the copper around it.
const MIN_SPAN_NM: f64 = 3_000_000.0;
/// The share of the view the box takes once zoomed.
const BOX_SHARE: f64 = 0.45;
/// The share of the view the whole package takes at zoom 1 (`canvas.rs`).
const FIT_SHARE: f64 = 0.9;
const MAX_ZOOM: f64 = 20_000.0;

/// The camera that frames `difference` on a package inside `bounds`
/// (min, max in nm).
pub fn target(bounds: (PointNm, PointNm), difference: &Difference) -> Camera {
    let (lo, hi) = difference
        .extent
        .unwrap_or((difference.at, difference.at));
    let span = |a: i64, b: i64| ((b - a) as f64).max(MIN_SPAN_NM);
    let width = ((bounds.1.x - bounds.0.x) as f64).max(1.0);
    let height = ((bounds.1.y - bounds.0.y) as f64).max(1.0);
    let fit = (width / span(lo.x, hi.x)).min(height / span(lo.y, hi.y));
    let zoom = (fit * BOX_SHARE / FIT_SHARE).clamp(1.0, MAX_ZOOM);
    let middle = |a: i64, b: i64| (a as f64 + b as f64) / 2.0;
    let board = (
        middle(bounds.0.x, bounds.1.x),
        middle(bounds.0.y, bounds.1.y),
    );
    Camera {
        zoom,
        pan: (middle(lo.x, hi.x) - board.0, middle(lo.y, hi.y) - board.1),
    }
}
