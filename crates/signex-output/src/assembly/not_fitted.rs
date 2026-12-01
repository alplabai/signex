//! Footprints the printed variant leaves out (#3376), on a board print and
//! an assembly drawing: a cross corner to corner over the box around the
//! footprint's pads, as the board view draws it (#3152). Which footprints is
//! the caller's decision. Rule: `docs/BOARD_OUTPUT.md`, "Not-fitted parts".

use std::collections::HashSet;

use signex_types::format::parse_pcb_layer;
use signex_types::pcb::{Footprint, PcbBoard, Point};
use signex_types::pcb_layer::{BoardSide, PcbLayer};
use uuid::Uuid;

use super::{AssemblyInk, AssemblyMark};

/// Room between the pads and the cross's ends, mm, as on the board view.
pub(crate) const CROSS_MARGIN_MM: f64 = 0.25;
/// Width of the cross's strokes, mm, as on the board view.
pub(crate) const CROSS_STROKE_MM: f64 = 0.2;
/// Points per quarter turn of a round pad when its box is taken.
const ROUND_STEPS: usize = 8;

/// One stroke of a cross, board mm.
pub(crate) type CrossStroke = [Point; 2];

/// The side `footprint` sits on; a footprint on no side's layer is a top
/// one, as the assembly drawing's designators read it.
pub(crate) fn footprint_side(footprint: &Footprint) -> BoardSide {
    parse_pcb_layer(&footprint.layer)
        .and_then(PcbLayer::side)
        .unwrap_or(BoardSide::Top)
}

/// The two strokes of the cross over `footprint`: the box around every one
/// of its pads, widened by [`CROSS_MARGIN_MM`]. `None` for a footprint
/// without a pad that makes copper.
pub(crate) fn cross_strokes(footprint: &Footprint) -> Option<[CrossStroke; 2]> {
    let mut points = footprint
        .pads
        .iter()
        .filter_map(|pad| pcb_geom::pad_shape(footprint, pad).ok())
        .flat_map(|shape| shape.ring(ROUND_STEPS))
        .map(|point| point.to_mm())
        .filter(|point| point.x.is_finite() && point.y.is_finite());
    let first = points.next()?;
    let (min, max) = points.fold((first, first), |(min, max), p| {
        (
            Point::new(min.x.min(p.x), min.y.min(p.y)),
            Point::new(max.x.max(p.x), max.y.max(p.y)),
        )
    });
    let (min, max) = (
        Point::new(min.x - CROSS_MARGIN_MM, min.y - CROSS_MARGIN_MM),
        Point::new(max.x + CROSS_MARGIN_MM, max.y + CROSS_MARGIN_MM),
    );
    Some([
        [min, max],
        [Point::new(min.x, max.y), Point::new(max.x, min.y)],
    ])
}

/// The cross strokes of the footprints of `board` named in `not_fitted`
/// that sit on one of `sides`, in board order.
pub(crate) fn crosses_on(
    board: &PcbBoard,
    not_fitted: &HashSet<Uuid>,
    sides: &[BoardSide],
) -> Vec<CrossStroke> {
    if not_fitted.is_empty() {
        return Vec::new();
    }
    board
        .footprints
        .iter()
        .filter(|footprint| not_fitted.contains(&footprint.uuid))
        .filter(|footprint| sides.contains(&footprint_side(footprint)))
        .filter_map(cross_strokes)
        .flatten()
        .collect()
}

/// The crosses of the `side` drawing, as its marks.
pub(super) fn marks(
    board: &PcbBoard,
    side: BoardSide,
    not_fitted: &HashSet<Uuid>,
    out: &mut Vec<AssemblyMark>,
) {
    for stroke in crosses_on(board, not_fitted, &[side]) {
        out.push(AssemblyMark::Stroke {
            points: stroke.to_vec(),
            closed: false,
            width_mm: CROSS_STROKE_MM,
            ink: AssemblyInk::NotFitted,
        });
    }
}
