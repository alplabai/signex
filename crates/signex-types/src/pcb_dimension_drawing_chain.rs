//! What a baseline, a datum and a leader dimension draw (#2906): the kinds
//! that run through a list of points. See docs/PCB_TOOLS.md, "Dimension
//! kinds".

use crate::pcb_dimension::{DimensionDrawing, LinearDimension};
use crate::pcb_dimension_drawing::{
    Sketch, quarter_turn, reversed, shift, side_of, unit_toward, upright_along,
};
use crate::pcb_dimension_style::DimensionTextPosition;
use crate::pcb_dimension_value::{DatumAxis, DimensionValue};
use crate::schematic::Point;

/// How far apart a baseline's dimension lines stand, in text heights.
pub const BASELINE_STEP_HEIGHTS: f64 = 2.0;

/// How long a datum's tick is, in text heights.
pub const DATUM_TICK_HEIGHTS: f64 = 1.0;

impl LinearDimension {
    /// A baseline dimension: one dimension line per measured point (`end`,
    /// then `points`), each from the base at `start` along `start` to
    /// `end`, the first `offset` off them and each further one
    /// [`BASELINE_STEP_HEIGHTS`] text heights further out; one extension
    /// line up the base and one from each point, then each line with its
    /// arrows and its value. `None` when `start` and `end` are the same.
    pub(crate) fn baseline_drawing(&self) -> Option<DimensionDrawing> {
        if !self.draws_from_finite_numbers() {
            return None;
        }
        let (along, _) = unit_toward(self.start, self.end)?;
        let DimensionValue::Lengths(distances) = self.value() else {
            return None;
        };
        let texts = self.value_texts();
        let style = &self.style;
        let normal = quarter_turn(along);
        let side = self.side();
        let step = side * self.text_height * BASELINE_STEP_HEIGHTS;
        let standoff = |i: usize| self.offset + step * i as f64;
        let measured: Vec<Point> = std::iter::once(self.end)
            .chain(self.points.iter().copied())
            .collect();
        let line = |i: usize| {
            let a = shift(self.start, normal, standoff(i));
            (a, shift(a, along, distances[i]))
        };
        let mut sketch = Sketch::default();
        let last = standoff(measured.len() - 1);
        sketch.stroke(
            shift(self.start, normal, side * style.extension_offset),
            shift(self.start, normal, last + side * style.extension_overshoot),
        );
        for (i, &at) in measured.iter().enumerate() {
            let height = (at.x - self.start.x) * normal.x + (at.y - self.start.y) * normal.y;
            let toward = side_of(standoff(i) - height, side);
            sketch.stroke(
                shift(at, normal, toward * style.extension_offset),
                shift(line(i).1, normal, toward * style.extension_overshoot),
            );
        }
        for (i, text) in texts.into_iter().enumerate() {
            let (a, b) = line(i);
            let Some((inward, _)) = unit_toward(a, b) else {
                continue;
            };
            sketch.stroke(a, b);
            sketch.arrow(style, a, inward);
            sketch.arrow(style, b, reversed(inward));
            let middle = Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
            sketch.label(
                self.value_place(middle, along, side),
                upright_along(along),
                text,
            );
        }
        Some(sketch.finish(self.start, self.value_mm()))
    }

    /// A datum dimension: a tick [`DATUM_TICK_HEIGHTS`] text heights long
    /// across the axis at the origin (`origin`, else `start`) and at each
    /// of `points`, on the side `offset` says, each with its signed offset
    /// along the axis running past the tick's end; the origin reads 0. The
    /// text position does not move these values.
    pub(crate) fn datum_drawing(&self) -> Option<DimensionDrawing> {
        if !self.draws_from_finite_numbers() {
            return None;
        }
        let origin = self.origin.unwrap_or(self.start);
        let axis = match self.axis.unwrap_or_default() {
            DatumAxis::X => Point::new(1.0, 0.0),
            DatumAxis::Y => Point::new(0.0, 1.0),
        };
        let tick = quarter_turn(axis);
        let tick = Point::new(tick.x * self.side(), tick.y * self.side());
        let style = &self.style;
        let zero = self.style.value_text(0.0, self.precision);
        let features = std::iter::once((origin, zero))
            .chain(self.points.iter().copied().zip(self.value_texts()));
        let mut sketch = Sketch::default();
        for (at, text) in features {
            let from = shift(at, tick, style.extension_offset);
            let to = shift(from, tick, self.text_height * DATUM_TICK_HEIGHTS);
            sketch.stroke(from, to);
            let reach = style.text_gap + self.text_length(&text) / 2.0;
            sketch.label(shift(to, tick, reach), upright_along(tick), text);
        }
        Some(sketch.finish(origin, self.value_mm()))
    }

    /// A leader: an arrow at its tip `start`, a line through the `points`
    /// elbows to `end` and its `text` beside `end`, level, on the side the
    /// last piece runs toward (Manual: `text_at` from `end`, in board
    /// axes). No text while it has none. `None` when every point is the
    /// same.
    pub(crate) fn leader_drawing(&self) -> Option<DimensionDrawing> {
        if !self.draws_from_finite_numbers() {
            return None;
        }
        let path: Vec<Point> = std::iter::once(self.start)
            .chain(self.points.iter().copied())
            .chain(std::iter::once(self.end))
            .collect();
        let pieces: Vec<(Point, Point)> = path
            .windows(2)
            .filter(|pair| unit_toward(pair[0], pair[1]).is_some())
            .map(|pair| (pair[0], pair[1]))
            .collect();
        let (&(first_a, first_b), &(last_a, last_b)) = (pieces.first()?, pieces.last()?);
        let mut sketch = Sketch::default();
        for &(a, b) in &pieces {
            sketch.stroke(a, b);
        }
        let (back, _) = unit_toward(first_a, first_b)?;
        sketch.arrow(&self.style, self.start, back);
        let text = self.text.clone().unwrap_or_default();
        if !text.is_empty() {
            let at = if self.style.text_position == DimensionTextPosition::Manual {
                shift(self.end, self.text_at, 1.0)
            } else {
                let toward = side_of(last_b.x - last_a.x, 1.0);
                let reach = self.style.text_gap + self.text_length(&text) / 2.0;
                Point::new(self.end.x + toward * reach, self.end.y)
            };
            sketch.label(at, 0.0, text);
        }
        Some(sketch.finish(self.end, self.value_mm()))
    }
}
