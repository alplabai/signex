//! A timing diagram placed on a sheet (#3522): WaveJSON source the renderer
//! draws as a timing diagram, always above the circuit and never mirrored.
//! The sheet keeps the source, the lane bindings and the drawn size, so
//! hit-testing, selection and export layout work without rendering. Format
//! and rules: `docs/architecture/snxsch-timing-diagram.md`.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{Point, SchDrawing, SchematicSheet};
use crate::format::UnknownFields;

/// Smallest scale a diagram takes, in percent.
pub const TIMING_SCALE_MIN_PERCENT: u16 = 10;

/// Largest scale a diagram takes, in percent.
pub const TIMING_SCALE_MAX_PERCENT: u16 = 1000;

/// The scale at which the diagram's text em is the sheet's default text size
/// (Q-S2).
pub const TIMING_SCALE_FULL_PERCENT: u16 = 100;

fn full_scale() -> u16 {
    TIMING_SCALE_FULL_PERCENT
}

fn is_full_scale(value: &u16) -> bool {
    *value == TIMING_SCALE_FULL_PERCENT
}

fn is_upright(value: &u8) -> bool {
    *value == 0
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// One lane bound to a net (Q-S4): the lane's index and the name it had when
/// it was bound. A renamed or reordered lane keeps the binding, shown as
/// stale; it never moves to another lane on its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LaneBinding {
    /// The lane's index in the diagram's lane order, from 0.
    pub lane: u32,
    /// The lane's name when it was bound.
    pub lane_name: String,
    /// The net's name.
    pub net: String,
    /// Keys of the binding this build does not know, written back.
    #[serde(flatten)]
    pub unknown: UnknownFields,
}

impl LaneBinding {
    /// Whether the lane now at [`Self::lane`] still carries the bound name;
    /// `None` is a lane index the diagram no longer has.
    pub fn is_current(&self, name_at_lane: Option<&str>) -> bool {
        name_at_lane == Some(self.lane_name.as_str())
    }
}

/// One placed timing diagram. `position` is the top-left corner of the
/// drawn box, which is the stored size scaled and turned.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SchTimingDiagram {
    pub uuid: Uuid,
    /// What findings, the caption and export summaries call the diagram;
    /// empty for an unnamed one. Names need not be unique.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub position: Point,
    /// Quarter turns clockwise on screen, 0 to 3.
    #[serde(default, skip_serializing_if = "is_upright")]
    pub rotation: u8,
    /// Percent, [`TIMING_SCALE_MIN_PERCENT`] to [`TIMING_SCALE_MAX_PERCENT`].
    #[serde(default = "full_scale", skip_serializing_if = "is_full_scale")]
    pub scale_percent: u16,
    /// The WaveJSON source, kept byte for byte.
    pub source: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bindings: Vec<LaneBinding>,
    /// The drawn width and height at 100 % and upright, mm (Q-S3); the
    /// renderer refreshes it.
    #[serde(default)]
    pub size_mm: [f64; 2],
    #[serde(default, skip_serializing_if = "is_false")]
    pub locked: bool,
    /// Keys of the diagram's row this build does not know, written back.
    #[serde(flatten)]
    pub unknown: UnknownFields,
}

impl SchTimingDiagram {
    /// An upright diagram at 100 % with its top-left corner at `position`.
    pub fn new(uuid: Uuid, position: Point, source: String, size_mm: [f64; 2]) -> Self {
        Self {
            uuid,
            name: String::new(),
            position,
            rotation: 0,
            scale_percent: TIMING_SCALE_FULL_PERCENT,
            source,
            bindings: Vec::new(),
            size_mm,
            locked: false,
            unknown: UnknownFields::default(),
        }
    }

    /// What findings, the caption and export summaries call the diagram, the
    /// `index`-th of its sheet (from 0, [`SchematicSheet::timing_diagrams`]
    /// order): its name, else the WaveJSON `head` text the caller read with
    /// the renderer, else "Timing diagram N" (N = `index` + 1). A name or
    /// head text that is blank counts as none.
    pub fn display_name(&self, index: usize, head_text: Option<&str>) -> String {
        if !self.name.trim().is_empty() {
            return self.name.clone();
        }
        match head_text.map(str::trim) {
            Some(head) if !head.is_empty() => head.to_string(),
            _ => format!("Timing diagram {}", index + 1),
        }
    }

    /// The scale as a factor.
    pub fn scale(&self) -> f64 {
        f64::from(self.scale_percent) / 100.0
    }

    /// Width and height of the drawn box, mm: the stored size scaled, its
    /// sides swapped on an odd number of quarter turns. A size that is not a
    /// finite positive number counts as 0.
    pub fn drawn_size(&self) -> (f64, f64) {
        let k = self.scale();
        let [w, h] = self
            .size_mm
            .map(|v| if v.is_finite() { v.max(0.0) * k } else { 0.0 });
        if self.rotation % 2 == 1 {
            (h, w)
        } else {
            (w, h)
        }
    }

    /// Top-left and bottom-right corners of the drawn box.
    pub fn bounds(&self) -> (Point, Point) {
        let (w, h) = self.drawn_size();
        (
            self.position,
            Point::new(self.position.x + w, self.position.y + h),
        )
    }

    pub fn centre(&self) -> Point {
        let (w, h) = self.drawn_size();
        Point::new(self.position.x + w / 2.0, self.position.y + h / 2.0)
    }

    /// Map the diagram through `f` (a move): its centre follows `f` and it
    /// keeps its turn.
    pub fn map_points(&mut self, f: impl Fn(Point) -> Point) {
        self.turn(0, f);
    }

    /// Turn the diagram `quarter_turns` clockwise and put its centre where
    /// `f` maps it. A mirror has no turn that matches it: callers refuse it.
    pub fn turn(&mut self, quarter_turns: u8, f: impl Fn(Point) -> Point) {
        let moved = f(self.centre());
        self.rotation = (self.rotation % 4 + quarter_turns % 4) % 4;
        let (w, h) = self.drawn_size();
        self.position = Point::new(moved.x - w / 2.0, moved.y - h / 2.0);
    }
}

/// `p`, a point of a diagram's drawing (mm from its top-left, at 100 % and
/// upright, the drawing `size` mm), on the sheet: scaled by `scale`, turned
/// `rotation` quarter turns clockwise on screen inside its turned box,
/// whose top-left is `position`. The one map the canvas, the export and ERC
/// place a drawing by.
pub fn timing_point_on_sheet(
    position: Point,
    rotation: u8,
    scale: f64,
    size: (f64, f64),
    p: [f64; 2],
) -> [f64; 2] {
    let (x, y) = (p[0] * scale, p[1] * scale);
    let (w, h) = (size.0 * scale, size.1 * scale);
    // Clockwise on screen, y down: right turns to down.
    let (dx, dy) = match rotation % 4 {
        1 => (h - y, x),
        2 => (w - x, h - y),
        3 => (y, w - x),
        _ => (x, y),
    };
    [position.x + dx, position.y + dy]
}

impl SchematicSheet {
    /// The sheet's timing diagrams in drawing order: the order
    /// [`SchTimingDiagram::display_name`] numbers them in, kept by a save.
    pub fn timing_diagrams(&self) -> impl Iterator<Item = &SchTimingDiagram> {
        self.drawings.iter().filter_map(|d| match d {
            SchDrawing::TimingDiagram(t) => Some(t),
            _ => None,
        })
    }
}
