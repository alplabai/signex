//! Measuring on an image (#3310): where a click snaps on an object, the
//! straight reading between two points, and the edge-to-edge gap between
//! two objects. All in the file frame (x right, y up) and integer nm, so
//! the viewer, the command line and the tests read the same numbers.
//! Rules: `docs/GERBER_VIEWER.md`, "Measure".
//!
//! The gap is `pcb_geom::shape_gap`, the one rule the board's own Measure
//! (`pcb_geom::edge_gap`) uses. `pcb_geom::Span` is not reused: it reads
//! the model's y-down frame, and an image is y up.

use pcb_geom::{PointNm, Shape, shape_gap};

use crate::image::{Object, ObjectKind};

/// Points per quarter turn of a round shape when its edge is walked.
const EDGE_STEPS: usize = 8;

/// What a snap landed on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapKind {
    /// The centre of a pad or a hole (the middle of a slot).
    Centre,
    /// A track end or a region vertex.
    Corner,
    /// The nearest point of an outline.
    Edge,
}

/// A point an object offers a click, and how far from the click it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Snap {
    pub at: PointNm,
    pub kind: SnapKind,
    /// Squared distance from the click, in nm.
    pub distance_sq: i128,
}

/// The straight reading between two points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    pub from: PointNm,
    pub to: PointNm,
}

impl Reading {
    /// `to.x - from.x`, in nm.
    pub fn dx(&self) -> i64 {
        self.to.x - self.from.x
    }

    /// How far `to` is above `from`, in nm (the frame's y is up).
    pub fn dy(&self) -> i64 {
        self.to.y - self.from.y
    }

    /// The straight length, in nm.
    pub fn distance(&self) -> f64 {
        (self.from.distance_sq(self.to) as f64).sqrt()
    }

    /// The direction from `from` to `to` in degrees, 0 to the right and
    /// counter-clockwise, in `[0, 360)`.
    pub fn angle_deg(&self) -> f64 {
        let angle = (self.dy() as f64).atan2(self.dx() as f64).to_degrees();
        let angle = if angle < 0.0 { angle + 360.0 } else { angle };
        if angle >= 360.0 { 0.0 } else { angle }
    }
}

/// The closest approach of two objects: its length and the two outline
/// points it runs between (one point twice when they touch).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gap {
    pub nm: i64,
    pub from: PointNm,
    pub to: PointNm,
}

impl Object {
    /// Where the object is centred: a pad's or a hole's own point, the
    /// middle of a slot. A track or a region has none.
    pub fn centre(&self) -> Option<PointNm> {
        match self.kind {
            ObjectKind::Flash { at }
            | ObjectKind::Hole {
                at, slot_to: None, ..
            } => Some(at),
            ObjectKind::Hole {
                at,
                slot_to: Some(end),
                ..
            } => Some(midpoint(at, end)),
            _ => None,
        }
    }

    /// Whether the object is a region (a plane or a pour).
    pub fn is_region(&self) -> bool {
        matches!(self.kind, ObjectKind::Region { .. })
    }

    /// The nearest point this object offers a click at `at` within
    /// `tolerance` nm: a centre or a corner first, else the nearest point
    /// of an outline. `None` when nothing is that close.
    pub fn snap(&self, at: PointNm, tolerance: i64) -> Option<Snap> {
        let reach = i128::from(tolerance.max(0)).pow(2);
        let points = self.snap_points();
        let nearest = points
            .iter()
            .map(|&(point, kind)| Snap {
                at: point,
                kind,
                distance_sq: point.distance_sq(at),
            })
            .filter(|snap| snap.distance_sq <= reach)
            .min_by_key(|snap| snap.distance_sq);
        nearest.or_else(|| self.nearest_edge(at, reach))
    }

    fn snap_points(&self) -> Vec<(PointNm, SnapKind)> {
        let mut points: Vec<(PointNm, SnapKind)> = match self.kind {
            ObjectKind::Flash { .. } => Vec::new(),
            ObjectKind::Hole { slot_to: None, .. } => Vec::new(),
            _ => self
                .anchors()
                .into_iter()
                .map(|point| (point, SnapKind::Corner))
                .collect(),
        };
        if let Some(centre) = self.centre() {
            points.push((centre, SnapKind::Centre));
        }
        points
    }

    fn nearest_edge(&self, at: PointNm, reach: i128) -> Option<Snap> {
        self.shapes
            .iter()
            .filter_map(|shape| nearest_on_outline(shape, at))
            .map(|point| Snap {
                at: point,
                kind: SnapKind::Edge,
                distance_sq: point.distance_sq(at),
            })
            .filter(|snap| snap.distance_sq <= reach)
            .min_by_key(|snap| snap.distance_sq)
    }
}

fn midpoint(a: PointNm, b: PointNm) -> PointNm {
    PointNm::new(a.x + (b.x - a.x) / 2, a.y + (b.y - a.y) / 2)
}

/// The point of `shape`'s outline nearest to `at`.
fn nearest_on_outline(shape: &Shape, at: PointNm) -> Option<PointNm> {
    let ring = shape.ring(EDGE_STEPS);
    let next = ring.iter().cycle().skip(1);
    ring.iter()
        .zip(next)
        .map(|(&a, &b)| closest_on_segment(a, b, at))
        .min_by_key(|point| point.distance_sq(at))
}

/// The point of segment `a`–`b` nearest to `p`, to the nearest nm.
fn closest_on_segment(a: PointNm, b: PointNm, p: PointNm) -> PointNm {
    let ab = b.minus(a);
    let len_sq = ab.dot(ab);
    if len_sq == 0 {
        return a;
    }
    let t = (p.minus(a).dot(ab) as f64 / len_sq as f64).clamp(0.0, 1.0);
    PointNm::new(
        a.x + (ab.x as f64 * t).round() as i64,
        a.y + (ab.y as f64 * t).round() as i64,
    )
}

/// The edge-to-edge gap between objects `a` and `b`: the closest approach
/// of any shape of one to any shape of the other. `None` when either has no
/// shape (an object that could not be built is drawn as a marker only).
pub fn edge_gap(a: &Object, b: &Object) -> Option<Gap> {
    a.shapes
        .iter()
        .flat_map(|sa| b.shapes.iter().map(move |sb| shape_gap(sa, sb)))
        .min_by_key(|(nm, ..)| *nm)
        .map(|(nm, from, to)| Gap { nm, from, to })
}

#[cfg(test)]
#[path = "measure_tests.rs"]
mod tests;
