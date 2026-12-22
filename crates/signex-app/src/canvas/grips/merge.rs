//! A grip drop applied to the object as it is at the release (UX edge
//! ruling, `docs/DECISIONS.md` 2026-12-22). The drop writes only the
//! coordinates the drag changed, over the object as it is now, so an edit
//! made while the grip was held (a stroke, a colour, a corner the grip does
//! not move) stays. It is cancelled when the object is gone, or when another
//! edit changed one of those coordinates, the object's shape (a polygon
//! with another vertex count, a curve of another kind) or the way it is
//! turned, or when the merge leaves a shape the grips never leave (a box
//! with no width, a corner radius past half the short side).

use signex_types::schematic::{
    ChildSheet, CurveShape, HarnessConnector, Point, SchDirective, SchDrawing, max_corner_radius,
};

#[cfg(test)]
mod tests;

/// Why a grip drop changed nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropCancelled {
    /// The object is no longer on the sheet.
    Gone,
    /// Another edit changed what the drag changes, or the object's shape.
    Changed,
}

/// What a grip drag dropped: the object when the drag began and as the drag
/// left it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GripMove<K> {
    pub(crate) from: K,
    pub(crate) now: K,
}

/// An object whose coordinates a grip drag changes.
pub(crate) trait GripGeometry: Clone {
    /// The name of its shape: a drop never lands on another shape.
    fn shape(&self) -> &'static str;
    /// Each coordinate a grip can change, in a fixed order.
    fn each_coord(&mut self, visit: &mut dyn FnMut(&mut f64));
    /// Whether the coordinates mean the same on `other` as on `self`: a
    /// connector turned another way puts its tip elsewhere.
    fn same_frame(&self, _other: &Self) -> bool {
        true
    }
    /// Whether the shape is one its grips could leave; a merge that makes a
    /// sound object unsound is cancelled.
    fn is_sound(&self) -> bool {
        true
    }
}

impl<K> GripMove<K> {
    /// The drop applied to `current`, the object as it is now: its own
    /// values, with each coordinate the drag changed set as the drag left
    /// it.
    pub(crate) fn onto(&self, current: Option<&K>) -> Result<K, DropCancelled>
    where
        K: GripGeometry,
    {
        let current = current.ok_or(DropCancelled::Gone)?;
        let same_shape = |k: &K| k.shape() == self.from.shape();
        if !same_shape(current) || !same_shape(&self.now) || !self.from.same_frame(current) {
            return Err(DropCancelled::Changed);
        }
        let coords = merged(&coords(&self.from), &coords(&self.now), &coords(current))?;
        let mut out = current.clone();
        let mut next = coords.into_iter();
        out.each_coord(&mut |c| {
            if let Some(v) = next.next() {
                *c = v;
            }
        });
        // Only a problem the merge brought: an object already stored with no
        // width (a file, an import) still takes a drag of its height.
        if current.is_sound() && !out.is_sound() {
            return Err(DropCancelled::Changed);
        }
        Ok(out)
    }
}

fn coords<K: GripGeometry>(object: &K) -> Vec<f64> {
    let mut out = Vec::new();
    object.clone().each_coord(&mut |c| out.push(*c));
    out
}

/// `current` with each coordinate where `now` differs from `from` taken
/// from `now`; cancelled when the lists differ in length or `current` no
/// longer holds `from` at one of those coordinates. Compared bit for bit:
/// an untouched coordinate is the very value the drag began with.
fn merged(from: &[f64], now: &[f64], current: &[f64]) -> Result<Vec<f64>, DropCancelled> {
    if from.len() != now.len() || from.len() != current.len() {
        return Err(DropCancelled::Changed);
    }
    let mut out = current.to_vec();
    for (i, (f, n)) in from.iter().zip(now).enumerate() {
        if f.to_bits() == n.to_bits() {
            continue;
        }
        if current[i].to_bits() != f.to_bits() {
            return Err(DropCancelled::Changed);
        }
        out[i] = *n;
    }
    Ok(out)
}

fn point(visit: &mut dyn FnMut(&mut f64), p: &mut Point) {
    visit(&mut p.x);
    visit(&mut p.y);
}

/// Whether the box with the corners `a` and `b` has a width and a height,
/// as a box grip always leaves it.
fn has_area(a: Point, b: Point) -> bool {
    (b.x - a.x).abs() > 0.0 && (b.y - a.y).abs() > 0.0
}

impl GripGeometry for HarnessConnector {
    fn shape(&self) -> &'static str {
        "harness-connector"
    }

    fn each_coord(&mut self, visit: &mut dyn FnMut(&mut f64)) {
        point(visit, &mut self.position);
        visit(&mut self.width);
    }

    /// The grips resize along the tip direction, which the rotation sets.
    fn same_frame(&self, other: &Self) -> bool {
        self.rotation.to_bits() == other.rotation.to_bits()
    }
}

impl GripGeometry for ChildSheet {
    fn shape(&self) -> &'static str {
        "sheet-symbol"
    }

    fn each_coord(&mut self, visit: &mut dyn FnMut(&mut f64)) {
        point(visit, &mut self.position);
        visit(&mut self.size.0);
        visit(&mut self.size.1);
    }
}

impl GripGeometry for SchDirective {
    fn shape(&self) -> &'static str {
        match self {
            Self::Blanket { .. } => "blanket",
            Self::CompileMask { .. } => "compile-mask",
            Self::DiffPair { .. } | Self::NetParameters { .. } => "point-directive",
        }
    }

    fn each_coord(&mut self, visit: &mut dyn FnMut(&mut f64)) {
        if let Self::Blanket { start, end, .. } | Self::CompileMask { start, end, .. } = self {
            point(visit, start);
            point(visit, end);
        }
    }

    fn is_sound(&self) -> bool {
        match self {
            Self::Blanket { start, end, .. } | Self::CompileMask { start, end, .. } => {
                has_area(*start, *end)
            }
            Self::DiffPair { .. } | Self::NetParameters { .. } => true,
        }
    }
}

impl GripGeometry for SchDrawing {
    fn shape(&self) -> &'static str {
        match self {
            Self::Rect { .. } => "rect",
            Self::Circle { .. } => "circle",
            Self::Arc { .. } => "arc",
            Self::Polyline { .. } => "polyline",
            Self::Curve(curve) => curve.shape.kind_name(),
            _ => "no-grips",
        }
    }

    fn each_coord(&mut self, visit: &mut dyn FnMut(&mut f64)) {
        match self {
            Self::Rect { start, end, .. } => {
                point(visit, start);
                point(visit, end);
            }
            Self::Circle { center, radius, .. } => {
                point(visit, center);
                visit(radius);
            }
            Self::Arc {
                start, mid, end, ..
            } => {
                for p in [start, mid, end] {
                    point(visit, p);
                }
            }
            Self::Polyline { points, .. } => {
                for p in points {
                    point(visit, p);
                }
            }
            Self::Curve(curve) => curve_coords(&mut curve.shape, visit),
            _ => {}
        }
    }

    fn is_sound(&self) -> bool {
        match self {
            Self::Rect { start, end, .. } => has_area(*start, *end),
            Self::Curve(curve) => match curve.shape {
                CurveShape::RoundRect {
                    from,
                    to,
                    corner_radius,
                } => {
                    has_area(from, to)
                        && (0.0..=max_corner_radius(from, to)).contains(&corner_radius)
                }
                _ => true,
            },
            _ => true,
        }
    }
}

fn curve_coords(shape: &mut CurveShape, visit: &mut dyn FnMut(&mut f64)) {
    match shape {
        CurveShape::Ellipse {
            center,
            radius_x,
            radius_y,
        } => {
            point(visit, center);
            visit(radius_x);
            visit(radius_y);
        }
        CurveShape::EllipticalArc {
            center,
            radius_x,
            radius_y,
            start_deg,
            end_deg,
        } => {
            point(visit, center);
            for v in [radius_x, radius_y, start_deg, end_deg] {
                visit(v);
            }
        }
        CurveShape::RoundRect {
            from,
            to,
            corner_radius,
        } => {
            point(visit, from);
            point(visit, to);
            visit(corner_radius);
        }
        CurveShape::Pie {
            center,
            radius,
            start_deg,
            end_deg,
        } => {
            point(visit, center);
            for v in [radius, start_deg, end_deg] {
                visit(v);
            }
        }
    }
}

/// A Bezier's four points: start, C1, C2, end.
impl GripGeometry for [Point; 4] {
    fn shape(&self) -> &'static str {
        "bezier"
    }

    fn each_coord(&mut self, visit: &mut dyn FnMut(&mut f64)) {
        for p in self {
            point(visit, p);
        }
    }
}

/// An image's box: its top-left corner and size, as its handles drag it.
impl GripGeometry for (Point, (f64, f64)) {
    fn shape(&self) -> &'static str {
        "image-box"
    }

    fn each_coord(&mut self, visit: &mut dyn FnMut(&mut f64)) {
        point(visit, &mut self.0);
        visit(&mut self.1.0);
        visit(&mut self.1.1);
    }
}

/// A timing diagram's scale in whole percent, as its scale grip drags it.
impl GripGeometry for u16 {
    fn shape(&self) -> &'static str {
        "timing-scale"
    }

    fn each_coord(&mut self, visit: &mut dyn FnMut(&mut f64)) {
        let mut percent = f64::from(*self);
        visit(&mut percent);
        // Only ever set to a value read from a `u16`: the press's, the
        // drag's or the current scale.
        *self = percent as u16;
    }
}
