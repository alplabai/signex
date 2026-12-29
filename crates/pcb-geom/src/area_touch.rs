//! Whether copper meets an area with holes (#2216): the join test the
//! ratsnest runs against a zone's copper, a fill piece or a solid zone.
//!
//! An area's holes are open: copper wholly inside a hole, touching none of
//! its edges, does not meet the area. A hole's edge is the area's copper,
//! so touching it counts. Integer nm, like the tests it builds on.

use crate::rect::RectNm;
use crate::region::Polygon;
use crate::ring_cross::rings_cross;
use crate::shape::Shape;
use crate::shape_overlap::{point_in_polygon, polygons_meet};
use crate::units::PointNm;

/// An area with the bounds of its open holes, for many tests against it: a
/// plane has thousands of holes, and copper is inside few of their bounds.
pub(crate) struct HoledArea<'a> {
    area: &'a Polygon,
    holes: Vec<(RectNm, &'a [PointNm])>,
}

impl<'a> HoledArea<'a> {
    pub fn new(area: &'a Polygon) -> Self {
        let holes = (area.holes.iter())
            .filter(|hole| hole.len() >= 3)
            .filter_map(|hole| Some((RectNm::bounding(hole.iter().copied())?, hole.as_slice())))
            .collect();
        HoledArea { area, holes }
    }

    /// Whether `shape` shares a point with the area.
    pub fn meets_shape(&self, shape: &Shape) -> bool {
        shape.overlaps_polygon(&self.area.outer) && !self.holds_shape_in_a_hole(shape)
    }

    fn holds_shape_in_a_hole(&self, shape: &Shape) -> bool {
        (self.holes_round(&shape.aabb())).any(|hole| shape_inside_hole(shape, hole))
    }

    /// Whether the two areas share a point.
    pub fn meets(&self, other: &HoledArea) -> bool {
        polygons_meet(&self.area.outer, &other.area.outer)
            && !other.holds_in_a_hole(&self.area.outer)
            && !self.holds_in_a_hole(&other.area.outer)
    }

    fn holds_in_a_hole(&self, ring: &[PointNm]) -> bool {
        RectNm::bounding(ring.iter().copied()).is_some_and(|bounds| {
            (self.holes_round(&bounds)).any(|hole| ring_inside_hole(ring, hole))
        })
    }

    /// The holes whose bounds hold all of `bounds`.
    fn holes_round(&self, bounds: &RectNm) -> impl Iterator<Item = &'a [PointNm]> {
        (self.holes.iter())
            .filter(|(round, _)| round.contains_rect(bounds))
            .map(|&(_, hole)| hole)
    }
}

/// Whether `shape` shares a point with `area`; the holes are read only when
/// the outer ring is met. The keepout check reads a keepout zone's area so
/// (#4345).
pub fn shape_meets_area(shape: &Shape, area: &Polygon) -> bool {
    shape.overlaps_polygon(&area.outer) && !HoledArea::new(area).holds_shape_in_a_hole(shape)
}

/// Whether two areas share a point; the holes are read only when the outer
/// rings meet.
pub(crate) fn areas_meet(a: &Polygon, b: &Polygon) -> bool {
    polygons_meet(&a.outer, &b.outer)
        && !HoledArea::new(b).holds_in_a_hole(&a.outer)
        && !HoledArea::new(a).holds_in_a_hole(&b.outer)
}

/// Whether `shape`, inside the bounds of the open hole, lies wholly in it.
fn shape_inside_hole(shape: &Shape, hole: &[PointNm]) -> bool {
    let edge_touched = (0..hole.len()).any(|i| {
        shape.overlaps(&Shape::Capsule {
            a: hole[i],
            b: hole[(i + 1) % hole.len()],
            radius: 0,
        })
    });
    !edge_touched && shape.overlaps_polygon(hole)
}

/// Whether the ring `ring`, inside the bounds of the open hole, lies wholly
/// in it: no edge of it meets an edge of the hole and one of its corners is
/// inside.
fn ring_inside_hole(ring: &[PointNm], hole: &[PointNm]) -> bool {
    (ring.first()).is_some_and(|&first| !rings_cross(ring, hole) && point_in_polygon(hole, first))
}

#[cfg(test)]
#[path = "area_touch_tests.rs"]
mod tests;
