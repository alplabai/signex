//! Measuring on a board (#2403): the straight distance between two points,
//! and the gap between the copper or bodies of two items, edge to edge.
//! Both answer in mm with the two points the gap runs between, so a canvas
//! can draw the ruler and an agent can read the numbers.

use signex_types::pcb::{PcbBoard, Point};

use crate::index::{BoardIndex, ItemRef};
use crate::shape::Shape;
use crate::units::PointNm;

/// A measured span: where it runs and how long it is. `from` and `to` are
/// board (model) points; the legs read in the shown axes, X right and Y up
/// (#2384), whatever the board origin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    pub from: Point,
    pub to: Point,
    /// The straight length in mm.
    pub distance_mm: f64,
    /// `to.x - from.x` in mm.
    pub dx_mm: f64,
    /// How far `to` is above `from`, in mm: `from.y - to.y`, as the
    /// model's y grows down the screen.
    pub dy_mm: f64,
}

impl Span {
    /// The span from `from` to `to`.
    pub fn between(from: Point, to: Point) -> Self {
        let (dx, dy) = (to.x - from.x, from.y - to.y);
        Span {
            from,
            to,
            distance_mm: dx.hypot(dy),
            dx_mm: dx,
            dy_mm: dy,
        }
    }
}

/// How far the outline of a shape sits from its core (segment or polygon).
fn reach(shape: &Shape) -> i64 {
    match *shape {
        Shape::Disc { radius, .. }
        | Shape::Capsule { radius, .. }
        | Shape::RoundRect { radius, .. }
        | Shape::Polygon { radius, .. } => radius.max(0),
        Shape::Rect { .. } => 0,
    }
}

/// `p` moved `by` nm towards `toward`.
fn step_towards(p: PointNm, toward: PointNm, by: i64) -> PointNm {
    let length = (p.distance_sq(toward) as f64).sqrt();
    if length <= 0.0 || by == 0 {
        return p;
    }
    let t = by as f64 / length;
    PointNm::new(
        p.x + ((toward.x - p.x) as f64 * t).round() as i64,
        p.y + ((toward.y - p.y) as f64 * t).round() as i64,
    )
}

/// The gap between two shapes and the outline points it runs between; a
/// zero-length span at the midpoint when they touch or overlap. In nm, so a
/// reader of fabrication files measures by the board's own rule.
pub fn shape_gap(a: &Shape, b: &Shape) -> (i64, PointNm, PointNm) {
    let separation = a.separation(b);
    let gap = separation.distance_nm();
    if gap == 0 {
        let mid = separation.midpoint();
        return (0, mid, mid);
    }
    let (core_a, core_b) = separation.between;
    (
        gap,
        step_towards(core_a, core_b, reach(a)),
        step_towards(core_b, core_a, reach(b)),
    )
}

/// The edge-to-edge gap between items `a` and `b` of `board`: the closest
/// approach of their copper (a pad, track or via), body (a footprint) or
/// outline edges (a drawn area). `None` when either is not on the board or
/// its geometry cannot be held.
pub fn edge_gap(board: &PcbBoard, a: ItemRef, b: ItemRef) -> Option<Span> {
    let index = BoardIndex::build_selectable(board);
    let shapes_of = |item: ItemRef| -> Vec<Shape> {
        index
            .items()
            .filter(|indexed| indexed.item == item)
            .map(|indexed| indexed.shape.clone())
            .collect()
    };
    let (shapes_a, shapes_b) = (shapes_of(a), shapes_of(b));
    let closest = shapes_a
        .iter()
        .flat_map(|sa| shapes_b.iter().map(move |sb| shape_gap(sa, sb)))
        .min_by_key(|(gap, ..)| *gap)?;
    let (_, from, to) = closest;
    Some(Span::between(from.to_mm(), to.to_mm()))
}

/// The gap between item `item` of `board` and the nearest edge of the board
/// outline (#4107), from the item's copper, body or outline edges as
/// [`edge_gap`] reads them; zero where the item crosses an edge. `None`
/// when the board has no outline of three corners, an outline corner does
/// not convert, or the item is not on the board.
pub fn outline_gap(board: &PcbBoard, item: ItemRef) -> Option<Span> {
    if board.outline.len() < 3 {
        return None;
    }
    let corners = (board.outline.iter())
        .map(|p| PointNm::from_mm(*p, "outline"))
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let edges: Vec<Shape> = (0..corners.len())
        .map(|i| Shape::Capsule {
            a: corners[i],
            b: corners[(i + 1) % corners.len()],
            radius: 0,
        })
        .collect();
    let index = BoardIndex::build_selectable(board);
    let closest = (index.items())
        .filter(|indexed| indexed.item == item)
        .flat_map(|indexed| edges.iter().map(|edge| shape_gap(&indexed.shape, edge)))
        .min_by_key(|(gap, ..)| *gap)?;
    let (_, from, to) = closest;
    Some(Span::between(from.to_mm(), to.to_mm()))
}

#[cfg(test)]
#[path = "measure_tests.rs"]
mod tests;
