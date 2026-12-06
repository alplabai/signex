//! The pieces the #2906 dimension kinds draw with: arrowheads, arcs as
//! strokes, and where a value sits. Each kind's geometry is in
//! `pcb_dimension_drawing_circle` (diameter, centre mark),
//! `pcb_dimension_drawing_angular` and `pcb_dimension_drawing_chain`
//! (baseline, datum, leader). See docs/PCB_TOOLS.md, "Dimension kinds".

use crate::pcb_dimension::{DimensionDrawing, DimensionLabel, LinearDimension, upright};
use crate::pcb_dimension_style::{ArrowStyle, DimensionStyle, DimensionTextPosition};
use crate::schematic::Point;

/// The largest turn one stroke of an arc spans, in degrees: a 90° arc is
/// 18 strokes.
pub const ARC_STEP_DEG: f64 = 5.0;

/// `p` moved `k` times `by`.
pub(crate) fn shift(p: Point, by: Point, k: f64) -> Point {
    Point::new(p.x + by.x * k, p.y + by.y * k)
}

/// The unit vector from `from` to `to` and their distance; `None` when the
/// distance is zero or not a number.
pub(crate) fn unit_toward(from: Point, to: Point) -> Option<(Point, f64)> {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let length = dx.hypot(dy);
    (length.is_finite() && length > 0.0).then(|| (Point::new(dx / length, dy / length), length))
}

/// `v` turned a quarter turn counter-clockwise.
pub(crate) fn quarter_turn(v: Point) -> Point {
    Point::new(-v.y, v.x)
}

/// `v` reversed.
pub(crate) fn reversed(v: Point) -> Point {
    Point::new(-v.x, -v.y)
}

/// The turn of text running along `v`, kept upright.
pub(crate) fn upright_along(v: Point) -> f64 {
    upright(v.y.atan2(v.x).to_degrees())
}

/// 1 or -1: the side of zero `v` is on; `otherwise` for zero.
pub(crate) fn side_of(v: f64, otherwise: f64) -> f64 {
    if v < 0.0 {
        -1.0
    } else if v > 0.0 {
        1.0
    } else {
        otherwise
    }
}

/// The strokes, arrowheads and texts of a drawing being built.
#[derive(Default)]
pub(crate) struct Sketch {
    pub strokes: Vec<(Point, Point)>,
    pub filled_arrows: Vec<[Point; 3]>,
    pub labels: Vec<DimensionLabel>,
}

impl Sketch {
    pub fn stroke(&mut self, a: Point, b: Point) {
        self.strokes.push((a, b));
    }

    /// An arrowhead of `style` with its tip at `tip`, its body running
    /// along the unit `back`.
    pub fn arrow(&mut self, style: &DimensionStyle, tip: Point, back: Point) {
        let across = quarter_turn(back);
        let half_width = style.arrow_width / 2.0;
        let wing = |k: f64| shift(shift(tip, back, style.arrow_length), across, k * half_width);
        match style.arrow_style {
            ArrowStyle::Open => {
                self.stroke(tip, wing(1.0));
                self.stroke(tip, wing(-1.0));
            }
            ArrowStyle::Filled => self.filled_arrows.push([tip, wing(1.0), wing(-1.0)]),
            ArrowStyle::None => {}
        }
    }

    /// The arc about `centre` of `radius` from the angle `from` turning
    /// `sweep` (radians, counter-clockwise when positive), as strokes of at
    /// most [`ARC_STEP_DEG`].
    pub fn arc(&mut self, centre: Point, radius: f64, from: f64, sweep: f64) {
        let pieces = (sweep.abs().to_degrees() / ARC_STEP_DEG).ceil().max(1.0) as usize;
        let at = |k: usize| {
            let angle = from + sweep * k as f64 / pieces as f64;
            Point::new(
                centre.x + radius * angle.cos(),
                centre.y + radius * angle.sin(),
            )
        };
        for k in 0..pieces {
            self.stroke(at(k), at(k + 1));
        }
    }

    pub fn label(&mut self, at: Point, rotation_deg: f64, text: String) {
        self.labels.push(DimensionLabel {
            at,
            rotation_deg,
            text,
        });
    }

    /// The drawing; its first text, or `at` unturned when it has none,
    /// is its `label_at`.
    pub fn finish(self, at: Point, value_mm: f64) -> DimensionDrawing {
        let (label_at, label_rotation_deg) = self
            .labels
            .first()
            .map_or((at, 0.0), |label| (label.at, label.rotation_deg));
        DimensionDrawing {
            strokes: self.strokes,
            filled_arrows: self.filled_arrows,
            label_at,
            label_rotation_deg,
            value_mm,
            labels: self.labels,
        }
    }
}

impl LinearDimension {
    /// Whether every number a #2906 kind draws from is finite and the text
    /// height above zero.
    pub(crate) fn draws_from_finite_numbers(&self) -> bool {
        let points = [self.start, self.end, self.text_at]
            .into_iter()
            .chain(self.vertex)
            .chain(self.origin)
            .chain(self.points.iter().copied());
        let numbers = [self.offset, self.text_height, self.mark_size.unwrap_or(0.0)];
        points.flat_map(|p| [p.x, p.y]).all(f64::is_finite)
            && numbers
                .iter()
                .chain(self.style.lengths().iter())
                .all(|v| v.is_finite())
            && self.text_height > 0.0
    }

    /// The centre of a value on a line through `middle` running along the
    /// unit `along`: Above puts it `text_gap` off the line on `side` (1 the
    /// quarter turn counter-clockwise from `along`, -1 the other), Inline
    /// on the line, Manual where `text_at` says from `middle`.
    pub(crate) fn value_place(&self, middle: Point, along: Point, side: f64) -> Point {
        let across = match self.style.text_position {
            DimensionTextPosition::Above => {
                Point::new(0.0, side * (self.style.text_gap + self.text_height / 2.0))
            }
            DimensionTextPosition::Inline => Point::new(0.0, 0.0),
            DimensionTextPosition::Manual => self.text_at,
        };
        shift(
            shift(middle, along, across.x),
            quarter_turn(along),
            across.y,
        )
    }
}

#[cfg(test)]
#[path = "pcb_dimension_drawing_tests.rs"]
mod tests;
