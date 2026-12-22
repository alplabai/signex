//! The resize grips of the box-shaped sheet objects (#4142). A Net Blanket
//! or Compile Mask region resizes like a rectangle: the opposite corner or
//! edge stays. A sheet symbol has the same eight grips; a drag that keeps
//! its top-left corner follows [`ChildSheet::with_size`] (the Size row's
//! rule), one that moves it follows [`ChildSheet::with_bounds`]. Rules:
//! `docs/DECISIONS.md`, 2026-12-20.

use super::{BoxSide, ShapeGrip, box_grips, resized_box};
use crate::schematic::{ChildSheet, Point, SchDirective};

/// Two coordinates are one when they share a 1 µm bucket (`Point::um_key`).
fn same(a: f64, b: f64) -> bool {
    Point::new(a, 0.0).um_key().0 == Point::new(b, 0.0).um_key().0
}

/// One coordinate of an entry when its box spans `old` and then `new`
/// (low end, high end): on an end that moves it travels with it, else it
/// stays.
fn moved_with_edge(v: f64, old: (f64, f64), new: (f64, f64)) -> f64 {
    if same(v, old.0) && !same(old.0, new.0) {
        new.0
    } else if same(v, old.1) && !same(old.1, new.1) {
        new.1
    } else {
        v
    }
}

impl SchDirective {
    /// The box grips of a region; none for a point directive.
    pub fn grips(&self) -> Vec<(ShapeGrip, Point)> {
        match self {
            Self::Blanket { start, end, .. } | Self::CompileMask { start, end, .. } => {
                box_grips(*start, *end)
            }
            Self::DiffPair { .. } | Self::NetParameters { .. } => Vec::new(),
        }
    }

    /// The directive with the box grip `grip` dragged to `to`, as a
    /// rectangle resizes (`grid_mm` none at zero); a point directive stays.
    #[must_use]
    pub fn resized_by_grip(&self, grip: ShapeGrip, to: Point, grid_mm: f64) -> Self {
        let mut out = self.clone();
        if let Self::Blanket { start, end, .. } | Self::CompileMask { start, end, .. } = &mut out {
            (*start, *end) = resized_box(*start, *end, grip, to, grid_mm);
        }
        out
    }
}

impl ChildSheet {
    /// The corner across from `position`.
    fn far_corner(&self) -> Point {
        Point::new(self.position.x + self.size.0, self.position.y + self.size.1)
    }

    /// Each resize grip of the sheet symbol and where it sits: the four
    /// corners and the four edge middles.
    pub fn grips(&self) -> Vec<(ShapeGrip, Point)> {
        box_grips(self.position, self.far_corner())
    }

    /// The sheet symbol with the box grip `grip` dragged to `to`: the
    /// opposite corner or edge stays, each edge at least `min_edge_mm` long,
    /// lengths on a grid of `grid_mm` (none at zero). A left or top grip
    /// moves the top-left corner with its edge. Any other grip leaves it as
    /// it is.
    #[must_use]
    pub fn resized_by_grip(
        &self,
        grip: ShapeGrip,
        to: Point,
        grid_mm: f64,
        min_edge_mm: f64,
    ) -> Self {
        let ShapeGrip::Box(side_x, side_y) = grip else {
            return self.clone();
        };
        let (a, b) = resized_box(self.position, self.far_corner(), grip, to, grid_mm);
        let (left, right) = (a.x.min(b.x), a.x.max(b.x));
        let (top, bottom) = (a.y.min(b.y), a.y.max(b.y));
        let width = (right - left).max(min_edge_mm);
        let height = (bottom - top).max(min_edge_mm);
        let x = if side_x == BoxSide::Min {
            right - width
        } else {
            left
        };
        let y = if side_y == BoxSide::Min {
            bottom - height
        } else {
            top
        };
        self.with_bounds(Point::new(x, y), (width, height))
    }

    /// The sheet symbol with its top-left corner at `position` and `size`:
    /// an entry on an edge that moves travels with it (a corner entry with
    /// each of its two edges that moves), every other entry keeps its place.
    /// With the top-left corner kept this is [`Self::with_size`]. Checks
    /// nothing: the engine refuses bounds this leaves wrong.
    #[must_use]
    pub fn with_bounds(&self, position: Point, size: (f64, f64)) -> Self {
        if same(position.x, self.position.x) && same(position.y, self.position.y) {
            return self.with_size(size);
        }
        let (old_min, old_max) = (self.position, self.far_corner());
        let mut out = self.clone();
        out.position = position;
        out.size = size;
        let new_max = out.far_corner();
        for pin in &mut out.pins {
            let p = &mut pin.position;
            p.x = moved_with_edge(p.x, (old_min.x, old_max.x), (position.x, new_max.x));
            p.y = moved_with_edge(p.y, (old_min.y, old_max.y), (position.y, new_max.y));
        }
        out
    }

    /// The sheet symbol at `size` with its top-left kept: an entry on the
    /// right edge travels with it, else one on the bottom edge travels with
    /// the bottom; an entry never slides along its edge. Checks nothing: the
    /// engine's resize refuses a size this leaves wrong.
    #[must_use]
    pub fn with_size(&self, size: (f64, f64)) -> Self {
        let (right, bottom) = (self.far_corner().x, self.far_corner().y);
        let mut out = self.clone();
        out.size = size;
        for pin in &mut out.pins {
            if same(pin.position.x, right) {
                pin.position.x = self.position.x + size.0;
            } else if same(pin.position.y, bottom) {
                pin.position.y = self.position.y + size.1;
            }
        }
        out
    }
}
