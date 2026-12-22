//! The resize grips of a sheet keepout (#4142): a box, corner and edge-middle
//! grips with the opposite corner or edge kept, as a rectangle resizes. The
//! geometry is the same in any frame, so the keepout's `x`, `y` may be
//! stored (from the frame's inner border) or placed on the sheet. Rules:
//! `docs/DECISIONS.md`, 2026-12-20.

use super::{ShapeGrip, box_grips, resized_box};
use crate::project::Keepout;
use crate::schematic::Point;

impl Keepout {
    fn top_left(&self) -> Point {
        Point::new(self.x, self.y)
    }

    fn bottom_right(&self) -> Point {
        Point::new(self.x + self.w, self.y + self.h)
    }

    /// The eight box grips of the keepout and where each sits.
    pub fn grips(&self) -> Vec<(ShapeGrip, Point)> {
        box_grips(self.top_left(), self.bottom_right())
    }

    /// The keepout with the box grip `grip` dragged to `to`, the opposite
    /// side kept and each side at least one step of `grid_mm` (the default
    /// grid at zero). Any other grip leaves it as it is.
    #[must_use]
    pub fn resized_by_grip(&self, grip: ShapeGrip, to: Point, grid_mm: f64) -> Self {
        let (a, b) = resized_box(self.top_left(), self.bottom_right(), grip, to, grid_mm);
        Self {
            x: a.x.min(b.x),
            y: a.y.min(b.y),
            w: (b.x - a.x).abs(),
            h: (b.y - a.y).abs(),
            ..self.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schematic::BoxSide;

    fn keepout() -> Keepout {
        Keepout {
            name: "Logo".into(),
            x: 20.0,
            y: 10.0,
            w: 40.0,
            h: 20.0,
            unknown: Default::default(),
        }
    }

    #[test]
    fn a_corner_drag_keeps_the_opposite_corner() {
        let k = keepout();
        let grip = ShapeGrip::Box(BoxSide::Max, BoxSide::Max);
        let out = k.resized_by_grip(grip, Point::new(70.0, 40.0), 1.27);
        assert_eq!((out.x, out.y, out.w, out.h), (20.0, 10.0, 50.0, 30.0));
        assert_eq!(out.name, "Logo");
    }

    #[test]
    fn an_edge_drag_moves_that_edge_alone() {
        let k = keepout();
        let grip = ShapeGrip::Box(BoxSide::Min, BoxSide::Mid);
        let out = k.resized_by_grip(grip, Point::new(15.0, 99.0), 1.27);
        assert_eq!((out.x, out.y, out.w, out.h), (15.0, 10.0, 45.0, 20.0));
    }

    #[test]
    fn a_side_never_goes_below_one_grid_step() {
        let k = keepout();
        let grip = ShapeGrip::Box(BoxSide::Max, BoxSide::Max);
        let out = k.resized_by_grip(grip, Point::new(0.0, 0.0), 2.54);
        assert_eq!((out.x, out.y), (20.0, 10.0));
        assert!((out.w - 2.54).abs() < 1e-9 && (out.h - 2.54).abs() < 1e-9);
    }
}
