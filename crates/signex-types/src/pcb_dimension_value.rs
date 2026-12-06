//! What each board dimension kind measures (#2507, #2906): one length, an
//! angle, one length per measured point, or nothing. See docs/PCB_TOOLS.md,
//! "Dimension kinds".

use serde::{Deserialize, Serialize};

use crate::pcb_dimension::LinearDimension;
use crate::pcb_dimension_kind::DimensionKind;
use crate::schematic::Point;

/// The axis a datum dimension measures its offsets along.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DatumAxis {
    /// Offsets across: `x` of the point less `x` of the origin.
    #[default]
    X,
    /// Offsets up or down: `y` of the point less `y` of the origin.
    Y,
}

impl DatumAxis {
    /// The signed offset of `at` from `origin` along this axis, in mm.
    pub fn offset(self, origin: Point, at: Point) -> f64 {
        match self {
            Self::X => at.x - origin.x,
            Self::Y => at.y - origin.y,
        }
    }
}

/// A dimension's measured value.
#[derive(Debug, Clone, PartialEq)]
pub enum DimensionValue {
    /// One length in mm: aligned, horizontal, vertical, radial, diameter.
    Length(f64),
    /// An angle in degrees, from 0 to 180: angular.
    Angle(f64),
    /// One length in mm per measured point, in order: a baseline's
    /// distances from its base, a datum's signed offsets from its origin.
    Lengths(Vec<f64>),
    /// Nothing measured: a leader, a centre mark, a kind this build does
    /// not know, or a dimension missing what its kind measures from.
    Unmeasured,
}

/// The angle at `vertex` between the directions to `a` and `b`, in degrees
/// from 0 to 180; `None` when either direction has no length or a number
/// is not finite.
pub fn angle_between(vertex: Point, a: Point, b: Point) -> Option<f64> {
    let (ax, ay) = (a.x - vertex.x, a.y - vertex.y);
    let (bx, by) = (b.x - vertex.x, b.y - vertex.y);
    let (la, lb) = (ax.hypot(ay), bx.hypot(by));
    let usable = |l: f64| l.is_finite() && l > 0.0;
    if !usable(la) || !usable(lb) {
        return None;
    }
    let cross = ax * by - ay * bx;
    let dot = ax * bx + ay * by;
    Some(cross.atan2(dot).abs().to_degrees())
}

impl LinearDimension {
    /// What this dimension measures, as its kind says. A datum without an
    /// `origin` measures from `start`, and without an `axis` along X.
    pub fn value(&self) -> DimensionValue {
        let Some(kind) = self.effective_kind() else {
            return DimensionValue::Unmeasured;
        };
        match kind {
            DimensionKind::Aligned
            | DimensionKind::Horizontal
            | DimensionKind::Vertical
            | DimensionKind::Radial
            | DimensionKind::Diameter => DimensionValue::Length(self.value_mm()),
            DimensionKind::Angular => self
                .vertex
                .and_then(|vertex| angle_between(vertex, self.start, self.end))
                .map_or(DimensionValue::Unmeasured, DimensionValue::Angle),
            DimensionKind::Baseline => self.baseline_distances(),
            DimensionKind::Datum => {
                let origin = self.origin.unwrap_or(self.start);
                let axis = self.axis.unwrap_or_default();
                DimensionValue::Lengths(
                    self.points
                        .iter()
                        .map(|&at| axis.offset(origin, at))
                        .collect(),
                )
            }
            DimensionKind::Leader | DimensionKind::CenterMark => DimensionValue::Unmeasured,
        }
    }

    /// A baseline's distances from its base at `start`, along `start` to
    /// `end`: `end`'s first, then each of `points`.
    fn baseline_distances(&self) -> DimensionValue {
        let Some((along, first)) = DimensionKind::Aligned.measure(self.start, self.end) else {
            return DimensionValue::Unmeasured;
        };
        let from_base =
            |at: &Point| (at.x - self.start.x) * along.x + (at.y - self.start.y) * along.y;
        let distances = std::iter::once(first)
            .chain(self.points.iter().map(from_base))
            .collect();
        DimensionValue::Lengths(distances)
    }

    /// The value as drawn: a length or angle in the dimension's style; a
    /// leader's text; nothing for a centre mark. A baseline or datum
    /// dimension shows its first value here (all of them:
    /// [`LinearDimension::value_texts`]).
    pub fn value_text(&self) -> String {
        match self.value() {
            DimensionValue::Length(mm) => self.length_text(mm),
            DimensionValue::Angle(degrees) => self.style.angle_text(degrees, self.precision),
            DimensionValue::Lengths(lengths) => lengths
                .first()
                .map(|&mm| self.length_text(mm))
                .unwrap_or_default(),
            DimensionValue::Unmeasured if self.effective_kind() == Some(DimensionKind::Leader) => {
                self.text.clone().unwrap_or_default()
            }
            DimensionValue::Unmeasured => String::new(),
        }
    }

    /// Every value as drawn: one per measured point for a baseline or datum
    /// dimension, otherwise [`LinearDimension::value_text`] alone.
    pub fn value_texts(&self) -> Vec<String> {
        match self.value() {
            DimensionValue::Lengths(lengths) => {
                lengths.iter().map(|&mm| self.length_text(mm)).collect()
            }
            _ => vec![self.value_text()],
        }
    }

    /// `mm` in the dimension's style; a radius reads `R` and a diameter `⌀`
    /// before the number.
    fn length_text(&self, mm: f64) -> String {
        let mark = match self.effective_kind() {
            Some(DimensionKind::Radial) => "R",
            Some(DimensionKind::Diameter) => "⌀",
            _ => return self.style.value_text(mm, self.precision),
        };
        let mut style = self.style.clone();
        style.prefix.push_str(mark);
        style.value_text(mm, self.precision)
    }
}

#[cfg(test)]
#[path = "pcb_dimension_value_tests.rs"]
mod tests;
