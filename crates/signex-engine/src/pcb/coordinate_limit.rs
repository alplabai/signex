//! The board coordinate limit (#4227): how far from the board file's zero
//! point, on each axis, a stored point may lie. An edit that leaves a point
//! outside is refused (`BoardEngine::execute_batch`); a board read from a
//! file is never refused, and what lies outside it is reported. Rules:
//! `docs/PCB_TOOLS.md`, "Board coordinate limit".
//!
//! Only stored points count: item positions, ends, arc points, area,
//! outline and room corners, string anchors, dimension points, the pads
//! and drawings of a footprint after its placement, and the board origin.
//! What is drawn around them (track width, pad size, text ink, an arc's
//! bulge) does not.

use std::collections::BTreeMap;

use signex_types::pcb::{Footprint, PcbBoard, Point};
use uuid::Uuid;

use super::items::BoardItemId;

/// What a stored point belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LimitedPart {
    Item(BoardItemId),
    Room(Uuid),
    /// The board outline.
    Outline,
    /// The board origin.
    Origin,
}

impl std::fmt::Display for LimitedPart {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (noun, id) = match *self {
            Self::Item(item) => match item {
                BoardItemId::Footprint(id) => ("footprint", id),
                BoardItemId::Segment(id) => ("track", id),
                BoardItemId::Via(id) => ("via", id),
                BoardItemId::Zone(id) => ("zone", id),
                BoardItemId::Text(id) => ("text", id),
                BoardItemId::Arc(id) => ("arc", id),
                BoardItemId::FreePad(id) => ("free pad", id),
                BoardItemId::Dimension(id) => ("dimension", id),
                BoardItemId::Graphic(id) => ("drawing", id),
            },
            Self::Room(id) => ("room", id),
            Self::Outline => return f.write_str("the board outline"),
            Self::Origin => return f.write_str("the board origin"),
        };
        write!(f, "{noun} {id}")
    }
}

/// The parts with a stored point outside it, each with all its points.
pub type Outside = BTreeMap<LimitedPart, Vec<Point>>;

/// Whether `point` is at most `limit_mm` from the file's zero point on
/// each axis.
pub fn is_inside(point: Point, limit_mm: f64) -> bool {
    point.x.abs() <= limit_mm && point.y.abs() <= limit_mm
}

/// Every part of `board` with a stored point outside `limit_mm`, with its
/// stored points, in a fixed order.
pub fn outside_limit(board: &PcbBoard, limit_mm: f64) -> Outside {
    let mut outside = Outside::new();
    let mut note = |part: LimitedPart, points: Vec<Point>| {
        if points.iter().any(|point| !is_inside(*point, limit_mm)) {
            outside.insert(part, points);
        }
    };
    for footprint in &board.footprints {
        let id = BoardItemId::Footprint(footprint.uuid);
        note(LimitedPart::Item(id), footprint_points(footprint));
    }
    for segment in &board.segments {
        let id = BoardItemId::Segment(segment.uuid);
        note(LimitedPart::Item(id), vec![segment.start, segment.end]);
    }
    for via in &board.vias {
        note(
            LimitedPart::Item(BoardItemId::Via(via.uuid)),
            vec![via.position],
        );
    }
    for zone in &board.zones {
        let holes = zone.holes.iter().flatten();
        let points = zone.outline.iter().chain(holes).copied().collect();
        note(LimitedPart::Item(BoardItemId::Zone(zone.uuid)), points);
    }
    for text in &board.texts {
        note(
            LimitedPart::Item(BoardItemId::Text(text.uuid)),
            vec![text.position],
        );
    }
    for arc in &board.free.arcs {
        let points = vec![arc.start, arc.mid, arc.end];
        note(LimitedPart::Item(BoardItemId::Arc(arc.uuid)), points);
    }
    for pad in &board.free.pads {
        note(
            LimitedPart::Item(BoardItemId::FreePad(pad.uuid)),
            vec![pad.position],
        );
    }
    for dimension in &board.free.dimensions {
        let points = vec![dimension.start, dimension.end, dimension.text_at];
        note(
            LimitedPart::Item(BoardItemId::Dimension(dimension.uuid)),
            points,
        );
    }
    for graphic in &board.graphics {
        let ends = [graphic.start, graphic.end, graphic.center]
            .into_iter()
            .flatten();
        let points = ends.chain(graphic.points.iter().copied()).collect();
        note(
            LimitedPart::Item(BoardItemId::Graphic(graphic.uuid)),
            points,
        );
    }
    for room in &board.rooms {
        note(LimitedPart::Room(room.uuid), room.outline.corners());
    }
    note(LimitedPart::Outline, board.outline.clone());
    note(LimitedPart::Origin, vec![board.options.origin.at]);
    outside
}

/// The first part of `after` outside the limit that was not outside it in
/// `before` with the same points: a part put or moved outside, or one that
/// was outside and was moved and is still outside.
pub fn first_newly_outside(before: &Outside, after: &Outside) -> Option<LimitedPart> {
    (after.iter())
        .find(|(part, points)| before.get(part) != Some(points))
        .map(|(part, _)| *part)
}

/// A footprint's stored points on the board: its position, and its pads'
/// and drawings' points placed by its transform.
fn footprint_points(footprint: &Footprint) -> Vec<Point> {
    let pads = footprint.pads.iter().map(|pad| pad.position);
    let drawings = footprint.graphics.iter().flat_map(|graphic| {
        let ends = [
            graphic.start,
            graphic.end,
            graphic.center,
            graphic.mid,
            graphic.position,
        ];
        ends.into_iter()
            .flatten()
            .chain(graphic.points.iter().copied())
    });
    let placed = pads
        .chain(drawings)
        .map(|local| footprint.local_to_board(local));
    std::iter::once(footprint.position).chain(placed).collect()
}
