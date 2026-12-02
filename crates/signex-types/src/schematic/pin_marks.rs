//! Edge marks of a placed pin: the active-low bubble on the outside edge of
//! the body, and on the inside edge the clock wedge, the hysteresis loop and
//! the glyph kinds (#3229). A pin that carries several draws all of them, as
//! separate glyphs, as the Symbol Editor shows them (#3130); there is no
//! combined glyph. Inside marks stack along the pin, nearest the edge first:
//! clock, hysteresis loop, glyph. Sizes and stacking: see
//! `crates/signex-types/docs/pin-design.md`, "Drawing the edge marks".

use super::pin_glyphs::glyph_strokes;
use super::{PinInsideMark, PinShapeStyle, Point, SymbolTransform};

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
    /// Hysteresis loop just inside the body: two open strokes, each a step
    /// from low to high, offset along the pin so they bound a loop.
    Hysteresis { strokes: [[Point; 4]; 2] },
    /// One of the glyph kinds (wave, arrow, pi, sigma, diamond, triangle)
    /// inside the body: a few open strokes.
    Glyph { strokes: Vec<Vec<Point>> },
}

impl PinMark {
    /// The mark as open polylines, for a drawing target with no circle of
    /// its own to match on; a bubble has none and returns an empty list.
    #[must_use]
    pub fn open_strokes(&self) -> Vec<Vec<Point>> {
        match self {
            Self::Bubble { .. } => Vec::new(),
            Self::ClockWedge { points } => vec![points.to_vec()],
            Self::Hysteresis { strokes } => strokes.iter().map(|s| s.to_vec()).collect(),
            Self::Glyph { strokes } => strokes.clone(),
        }
    }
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

    /// Whether the pin draws the hysteresis loop on its inside edge. The
    /// three styles share one glyph.
    #[must_use]
    pub fn has_hysteresis(self) -> bool {
        matches!(
            self,
            Self::HysteresisInput | Self::HysteresisOutput | Self::Schmitt
        )
    }
}

/// Where the hysteresis loop sits inside the body, mm along the pin: first
/// and last x of the strokes, the two step positions.
const HYST_NEAR_MM: f64 = 0.2;
const HYST_FAR_MM: f64 = 1.4;
const HYST_STEP_LOW_MM: f64 = 0.6;
const HYST_STEP_HIGH_MM: f64 = 1.0;
/// Half the height of the loop, across the pin, mm.
pub const PIN_HYSTERESIS_HALF_HEIGHT_MM: f64 = 0.4;

/// How far one inside mark pushes the next one into the body, mm along the
/// pin: the clock wedge, then a loop or a glyph (each ends by 1.4 mm).
const CLOCK_SPAN_MM: f64 = 1.0;
const SLOT_SPAN_MM: f64 = HYST_FAR_MM;
/// Distance of a glyph's centre from the start of its slot, mm.
const GLYPH_CENTER_MM: f64 = 0.8;

/// The edge marks of a pin whose stub meets the body at `body_end`, with
/// `dir` the unit tip-to-body direction, both in library space; `t` takes
/// them to world space. Outside edge first, then inside edge.
pub(super) fn pin_marks(
    style: PinShapeStyle,
    inside_mark: Option<PinInsideMark>,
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
    // How deep the inside marks drawn so far reach, mm along the pin.
    let mut slot = 0.0;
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
        slot += CLOCK_SPAN_MM;
    }
    if style.has_hysteresis() || inside_mark == Some(PinInsideMark::Schmitt) {
        marks.push(hysteresis(body_end, dir, slot, t));
        slot += SLOT_SPAN_MM;
    }
    if let Some(glyph) = inside_mark.filter(|m| *m != PinInsideMark::Schmitt) {
        marks.push(PinMark::Glyph {
            strokes: glyph_strokes(glyph, along(slot + GLYPH_CENTER_MM), t),
        });
    }
    marks
}

/// The hysteresis loop `slot` mm inside the body edge.
fn hysteresis(body_end: Point, dir: (f64, f64), slot: f64, t: &SymbolTransform) -> PinMark {
    let (dx, dy) = dir;
    let (px, py) = (-dy, dx);
    let h = PIN_HYSTERESIS_HALF_HEIGHT_MM;
    let at = |u: f64, v: f64| {
        t.apply(Point::new(
            body_end.x + dx * (slot + u) + px * v,
            body_end.y + dy * (slot + u) + py * v,
        ))
    };
    let step = |mid: f64| {
        [
            at(HYST_NEAR_MM, -h),
            at(mid, -h),
            at(mid, h),
            at(HYST_FAR_MM, h),
        ]
    };
    PinMark::Hysteresis {
        strokes: [step(HYST_STEP_HIGH_MM), step(HYST_STEP_LOW_MM)],
    }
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
