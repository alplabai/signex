//! Where a timing diagram's drawing lands on the sheet (#3522): scaled by
//! its scale, turned in quarter turns clockwise on screen, with the turned
//! box's top-left corner at the diagram's position. The canvas and the
//! export map every point through it.

use signex_types::schematic::{Point, SchTimingDiagram};

/// The map from drawing mm (x right, y down from its top-left, at 100 %
/// and upright) to sheet mm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimingPlacement {
    position: Point,
    rotation: u8,
    scale: f64,
    /// The drawing's width and height at 100 %, upright.
    size: (f64, f64),
}

impl TimingPlacement {
    /// The placement of `diagram` drawn at `size` (mm at 100 %, upright).
    #[must_use]
    pub fn of(diagram: &SchTimingDiagram, size: (f64, f64)) -> Self {
        let finite = |v: f64| if v.is_finite() { v.max(0.0) } else { 0.0 };
        Self {
            position: diagram.position,
            rotation: diagram.rotation % 4,
            scale: diagram.scale(),
            size: (finite(size.0), finite(size.1)),
        }
    }

    /// The scale as a factor: a length in the drawing times this is a
    /// length on the sheet.
    #[must_use]
    pub fn scale(&self) -> f64 {
        self.scale
    }

    /// Quarter turns clockwise, 0 to 3.
    #[must_use]
    pub fn rotation(&self) -> u8 {
        self.rotation
    }

    /// `p`, a point of the drawing, on the sheet.
    #[must_use]
    pub fn to_sheet(&self, p: [f64; 2]) -> [f64; 2] {
        let k = self.scale;
        let (x, y) = (p[0] * k, p[1] * k);
        let (w, h) = (self.size.0 * k, self.size.1 * k);
        // Clockwise on screen, y down: right turns to down.
        let (dx, dy) = match self.rotation {
            1 => (h - y, x),
            2 => (w - x, h - y),
            3 => (y, w - x),
            _ => (x, y),
        };
        [self.position.x + dx, self.position.y + dy]
    }

    /// The turned box on the sheet: top-left and bottom-right.
    #[must_use]
    pub fn bounds(&self) -> ([f64; 2], [f64; 2]) {
        let (w, h) = (self.size.0 * self.scale, self.size.1 * self.scale);
        let (w, h) = if self.rotation % 2 == 1 {
            (h, w)
        } else {
            (w, h)
        };
        let at = [self.position.x, self.position.y];
        (at, [at[0] + w, at[1] + h])
    }
}
