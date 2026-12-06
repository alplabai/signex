//! What an angular dimension draws (#2906). See docs/PCB_TOOLS.md,
//! "Dimension kinds".

use crate::pcb_dimension::{DimensionDrawing, LinearDimension};
use crate::pcb_dimension_drawing::{
    Sketch, quarter_turn, reversed, shift, side_of, unit_toward, upright_along,
};
use crate::schematic::Point;

impl LinearDimension {
    /// The radius of an angular dimension's arc: the distance `offset`
    /// says (the placing click's distance from the vertex), or the nearer
    /// of `start` and `end` while it is zero.
    pub fn angular_radius(&self) -> Option<f64> {
        let vertex = self.vertex?;
        let (_, to_start) = unit_toward(vertex, self.start)?;
        let (_, to_end) = unit_toward(vertex, self.end)?;
        let radius = if self.offset == 0.0 {
            to_start.min(to_end)
        } else {
            self.offset.abs()
        };
        radius.is_finite().then_some(radius)
    }

    /// An angular dimension: an arc about `vertex` from the direction of
    /// `start` to the direction of `end`, the shorter way round, an arrow
    /// at each end, an extension line along each direction from its point
    /// to past the arc, and the value (the degrees) on the arc's middle:
    /// Above outside the arc, Inline on it, Manual at `text_at` from it
    /// (`x` along the arc, `y` away from the vertex). `None` without a
    /// vertex or for an angle of zero.
    pub(crate) fn angular_drawing(&self) -> Option<DimensionDrawing> {
        if !self.draws_from_finite_numbers() {
            return None;
        }
        let vertex = self.vertex?;
        let radius = self.angular_radius()?;
        let (ua, la) = unit_toward(vertex, self.start)?;
        let (ub, lb) = unit_toward(vertex, self.end)?;
        let sweep = (ua.x * ub.y - ua.y * ub.x).atan2(ua.x * ub.x + ua.y * ub.y);
        if sweep == 0.0 {
            return None;
        }
        let style = &self.style;
        let mut sketch = Sketch::default();
        for (u, length) in [(ua, la), (ub, lb)] {
            let toward = side_of(radius - length, 1.0);
            sketch.stroke(
                shift(vertex, u, length + toward * style.extension_offset),
                shift(vertex, u, radius + toward * style.extension_overshoot),
            );
        }
        let from = ua.y.atan2(ua.x);
        sketch.arc(vertex, radius, from, sweep);
        let turn = side_of(sweep, 1.0);
        let tangent_a = quarter_turn(ua);
        let tangent_b = quarter_turn(ub);
        sketch.arrow(
            style,
            shift(vertex, ua, radius),
            Point::new(tangent_a.x * turn, tangent_a.y * turn),
        );
        sketch.arrow(
            style,
            shift(vertex, ub, radius),
            reversed(Point::new(tangent_b.x * turn, tangent_b.y * turn)),
        );
        let middle_angle = from + sweep / 2.0;
        let outward = Point::new(middle_angle.cos(), middle_angle.sin());
        // Along the arc, clockwise, so its quarter turn points outward.
        let along = reversed(quarter_turn(outward));
        let at = self.value_place(shift(vertex, outward, radius), along, 1.0);
        sketch.label(at, upright_along(along), self.value_text());
        Some(sketch.finish(vertex, self.value_mm()))
    }
}
