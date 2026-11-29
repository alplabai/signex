//! Edge marks of a placed pin: the active-low bubble on the outside edge of
//! the body and the clock wedge on the inside edge. A pin that carries both
//! draws both, as two glyphs, as the Symbol Editor shows them (#3130); there
//! is no combined inverted-clock glyph. Sizes: see
//! `crates/signex-types/docs/pin-design.md`, "Drawing the edge marks".

use super::{PinShapeStyle, Point, SymbolTransform};

/// Radius of the active-low bubble, mm.
pub const PIN_BUBBLE_RADIUS_MM: f64 = 0.4;
/// Half the width of the clock wedge, across the pin, mm.
pub const PIN_CLOCK_HALF_WIDTH_MM: f64 = 0.6;
/// How far the clock wedge reaches into the body, mm.
pub const PIN_CLOCK_DEPTH_MM: f64 = 0.8;

/// One edge mark of a placed pin, in world (schematic, Y-down) mm.
#[derive(Debug, Clone, PartialEq)]
pub enum PinMark {
    /// Active-low bubble, just outside the body, touching its edge.
    Bubble { center: Point, radius: f64 },
    /// Clock wedge just inside the body: an open stroke from one base corner
    /// on the body edge, through the apex inside, to the other.
    ClockWedge { points: [Point; 3] },
}

impl PinShapeStyle {
    /// Whether the pin draws the active-low bubble on its outside edge.
    #[must_use]
    pub fn has_bubble(self) -> bool {
        matches!(self, Self::InvertedBubble | Self::InvertedClockBubble)
    }

    /// Whether the pin draws the clock wedge on its inside edge.
    #[must_use]
    pub fn has_clock(self) -> bool {
        matches!(self, Self::ClockTriangle | Self::InvertedClockBubble)
    }
}

/// The edge marks of a pin whose stub meets the body at `body_end`, with
/// `dir` the unit tip-to-body direction, both in library space; `t` takes
/// them to world space. Outside edge first, then inside edge.
pub(super) fn pin_marks(
    style: PinShapeStyle,
    body_end: Point,
    dir: (f64, f64),
    t: &SymbolTransform,
) -> Vec<PinMark> {
    let (dx, dy) = dir;
    let along = |d: f64| Point::new(body_end.x + dx * d, body_end.y + dy * d);
    let mut marks = Vec::new();
    if style.has_bubble() {
        marks.push(PinMark::Bubble {
            center: t.apply(along(-PIN_BUBBLE_RADIUS_MM)),
            radius: PIN_BUBBLE_RADIUS_MM,
        });
    }
    if style.has_clock() {
        // Across the pin: the direction turned a quarter.
        let (px, py) = (-dy, dx);
        let w = PIN_CLOCK_HALF_WIDTH_MM;
        marks.push(PinMark::ClockWedge {
            points: [
                t.apply(Point::new(body_end.x + px * w, body_end.y + py * w)),
                t.apply(along(PIN_CLOCK_DEPTH_MM)),
                t.apply(Point::new(body_end.x - px * w, body_end.y - py * w)),
            ],
        });
    }
    marks
}

/// Where the drawn stub stops, in library space: at the body, or at the
/// outer side of the bubble so the stub does not run through it. A stub
/// shorter than the bubble shrinks to its tip, never past it.
pub(super) fn stub_end(style: PinShapeStyle, body_end: Point, dir: (f64, f64), len: f64) -> Point {
    if !style.has_bubble() {
        return body_end;
    }
    let back = (2.0 * PIN_BUBBLE_RADIUS_MM).min(len);
    Point::new(body_end.x - dir.0 * back, body_end.y - dir.1 * back)
}

#[cfg(test)]
#[path = "pin_marks_tests.rs"]
mod tests;
