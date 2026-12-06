//! What a diameter and a centre mark dimension draw (#2906). See
//! docs/PCB_TOOLS.md, "Dimension kinds".

use crate::pcb_dimension::{DimensionDrawing, LinearDimension};
use crate::pcb_dimension_drawing::{Sketch, reversed, shift, unit_toward, upright_along};
use crate::pcb_dimension_style::DimensionTextPosition;
use crate::schematic::Point;

/// A centre mark's arm without a `mark_size`, as a share of the radius.
pub const CENTER_MARK_DEFAULT_SHARE: f64 = 0.2;

impl LinearDimension {
    /// A diameter dimension: a line across the circle through its centre
    /// `start` and the rim point `end`, an arrow on the rim at each end and
    /// the value (`⌀` and the diameter) placed as an aligned one's. `None`
    /// when `start` and `end` are the same point.
    pub(crate) fn diameter_drawing(&self) -> Option<DimensionDrawing> {
        if !self.draws_from_finite_numbers() {
            return None;
        }
        let (along, radius) = unit_toward(self.start, self.end)?;
        let (a, b) = (shift(self.start, along, -radius), self.end);
        let text = self.value_text();
        let mut sketch = Sketch::default();
        if self.style.text_position == DimensionTextPosition::Inline {
            // The line breaks around the value, as an aligned one's does.
            let reach = radius - (self.text_length(&text) / 2.0 + self.style.text_gap);
            if reach > 0.0 {
                sketch.stroke(a, shift(a, along, reach));
                sketch.stroke(shift(b, along, -reach), b);
            }
        } else {
            sketch.stroke(a, b);
        }
        sketch.arrow(&self.style, a, along);
        sketch.arrow(&self.style, b, reversed(along));
        let at = self.value_place(self.start, along, self.side());
        sketch.label(at, upright_along(along), text);
        Some(sketch.finish(self.start, 2.0 * radius))
    }

    /// A centre mark: a cross on the centre `start`, each arm `mark_size`
    /// long, or [`CENTER_MARK_DEFAULT_SHARE`] of the radius to `end`, and
    /// never past the rim. No arrow, no text. `None` for an arm of no
    /// length.
    pub(crate) fn center_mark_drawing(&self) -> Option<DimensionDrawing> {
        if !self.draws_from_finite_numbers() {
            return None;
        }
        let radius = (self.end.x - self.start.x).hypot(self.end.y - self.start.y);
        let arm = self.mark_size.unwrap_or(radius * CENTER_MARK_DEFAULT_SHARE);
        let arm = if radius > 0.0 { arm.min(radius) } else { arm };
        // Every number is finite here, so the arm is too.
        if arm <= 0.0 {
            return None;
        }
        let c = self.start;
        let mut sketch = Sketch::default();
        sketch.stroke(Point::new(c.x - arm, c.y), Point::new(c.x + arm, c.y));
        sketch.stroke(Point::new(c.x, c.y - arm), Point::new(c.x, c.y + arm));
        Some(sketch.finish(c, 0.0))
    }
}
