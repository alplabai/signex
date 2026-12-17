//! A board dimension (#2373): the distance between two points, drawn as a
//! dimension line standing off them, two extension lines, an arrow at each
//! end and the measured value. Its kind (#2507) says what it measures:
//! along the two points, across or up, or the radius of an arc or circle
//! (`DimensionKind`). Its look is a `DimensionStyle` (#2868). The board
//! keeps them in `PcbBoard::free` (see docs/PCB_TOOLS.md, "Dimension").

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::format::{parse_pcb_layer, pcb_layer_token};
use crate::pcb::{PCB_DEFAULT_GRAPHIC_WIDTH_MM, PCB_DEFAULT_TEXT_SIZE_MM};
use crate::pcb_dimension_kind::DimensionKind;
use crate::pcb_dimension_style::{
    ArrowStyle, DimensionDefaults, DimensionStyle, DimensionTextPosition,
};
use crate::pcb_dimension_value::DatumAxis;
use crate::pcb_layer::{PcbLayer, TechnicalLayer};
use crate::schematic::Point;

/// Decimals of the value a new dimension shows.
pub const DIMENSION_DEFAULT_PRECISION: u8 = 2;

/// The most decimals a dimension shows.
pub const DIMENSION_MAX_PRECISION: u8 = 6;

/// How many of `DimensionDrawing::strokes` are extension lines, first.
pub const EXTENSION_STROKES: usize = 2;

/// A dimension measuring from `start` to `end` the way its kind says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoardDimension {
    pub uuid: Uuid,
    /// Read it through [`BoardDimension::effective_kind`], set it through
    /// [`BoardDimension::set_kind`]: while `unknown_kind` is set this is a
    /// placeholder that must never act.
    #[serde(default)]
    pub(crate) kind: DimensionKind,
    pub start: Point,
    pub end: Point,
    /// The arc or circle a radial dimension measures (`start` is its
    /// centre): see [`crate::pcb_dimension_kind::MeasuredCircle::uuid`]
    /// for the ids of a pad's rim and drill hole; `None` for the other
    /// kinds.
    #[serde(default)]
    pub measures: Option<Uuid>,
    /// How far the dimension line stands off `start`–`end`, in mm, along the
    /// quarter turn counter-clockwise from the direction the kind measures
    /// along; negative is the other side. A radial dimension has none.
    #[serde(default)]
    pub offset: f64,
    #[serde(default)]
    pub layer: String,
    #[serde(default)]
    pub line_width: f64,
    #[serde(default)]
    pub text_height: f64,
    #[serde(default)]
    pub precision: u8,
    #[serde(default)]
    pub style: DimensionStyle,
    /// The value's centre when the text position is Manual, in mm from the
    /// middle of the dimension line: `x` along `start` to `end`, `y` along
    /// the quarter turn `offset` is measured on. It moves and turns with
    /// the dimension.
    #[serde(default = "middle_of_the_line")]
    pub text_at: Point,
    /// A locked dimension refuses a move, a delete and an edit until it is
    /// unlocked (#2582); a locked radial one no longer follows its circle.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    // The fields of the #2906 kinds; each is empty for the kinds before
    // them (see `DimensionKind` for which kind reads which).
    /// An angular dimension's second edge (`measures` is the first).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measures_2: Option<Uuid>,
    /// An angular dimension's vertex, where its two directions meet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vertex: Option<Point>,
    /// A leader's note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// A baseline's further measured points, a datum's features, or a
    /// leader's elbows, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<Point>,
    /// A datum's origin; `None` measures from `start`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Point>,
    /// A datum's axis; `None` is X.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis: Option<DatumAxis>,
    /// A centre mark's arm length in mm; `None` draws it a fifth of the
    /// circle's radius.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark_size: Option<f64>,
    /// A kind this build does not know, as the file names it (a later
    /// build's kind). Such a dimension draws and measures nothing, its
    /// board opens read-only and its token is written back unchanged.
    /// `kind` is then a placeholder and [`BoardDimension::effective_kind`]
    /// is `None`. Kept beside `kind` so `DimensionKind` stays `Copy` for
    /// the tools that carry it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unknown_kind: Option<String>,
}

/// The default `BoardDimension::text_at`.
fn middle_of_the_line() -> Point {
    Point::new(0.0, 0.0)
}

/// The strokes and the value of a dimension, in board mm.
#[derive(Debug, Clone, PartialEq)]
pub struct DimensionDrawing {
    /// The two extension lines (drawn at the extension width), then the
    /// dimension line, in two pieces when the value is inline, then the
    /// sides of open arrows (at the line width).
    pub strokes: Vec<(Point, Point)>,
    /// Filled arrowheads: the tip, then the two corners of the open end.
    pub filled_arrows: Vec<[Point; 3]>,
    /// The centre of the value's text.
    pub label_at: Point,
    /// The value's turn in degrees, above -90 and at most 90, so it never
    /// reads upside down.
    pub label_rotation_deg: f64,
    /// The measured distance in mm.
    pub value_mm: f64,
    /// Every text the dimension draws, in order: its value, one value per
    /// measured point of a baseline or datum dimension (a datum's origin
    /// first), a leader's note, none for a centre mark. The first sits at
    /// `label_at`.
    pub labels: Vec<DimensionLabel>,
}

/// One text a dimension draws, in board mm.
#[derive(Debug, Clone, PartialEq)]
pub struct DimensionLabel {
    /// The centre of the text.
    pub at: Point,
    /// The text's turn in degrees, above -90 and at most 90.
    pub rotation_deg: f64,
    pub text: String,
}

impl BoardDimension {
    /// A dimension from `start` to `end` standing `offset` mm off them, on
    /// the Dimensions layer with the PCB default line width and text height
    /// and the look dimensions had before their settings; its Manual point
    /// starts where Above puts the value, as a saved one reads.
    pub fn new(id: Uuid, start: Point, end: Point, offset: f64) -> Self {
        let mut dimension = Self {
            uuid: id,
            kind: DimensionKind::Aligned,
            start,
            end,
            measures: None,
            offset,
            layer: pcb_layer_token(PcbLayer::Technical(TechnicalLayer::Dimensions)),
            line_width: PCB_DEFAULT_GRAPHIC_WIDTH_MM,
            text_height: PCB_DEFAULT_TEXT_SIZE_MM,
            precision: DIMENSION_DEFAULT_PRECISION,
            style: DimensionStyle::default(),
            text_at: Point::new(0.0, 0.0),
            locked: false,
            measures_2: None,
            vertex: None,
            text: None,
            points: Vec::new(),
            origin: None,
            axis: None,
            mark_size: None,
            unknown_kind: None,
        };
        dimension.text_at = dimension.above_text_at();
        dimension
    }

    /// This dimension with the line width, text height, decimals and look
    /// of `defaults`. A Manual value starts where Above puts it.
    pub fn with_defaults(mut self, defaults: &DimensionDefaults) -> Self {
        self.line_width = defaults.line_width;
        self.text_height = defaults.text_height;
        self.precision = defaults.precision;
        self.style = defaults.style.clone();
        self.text_at = self.above_text_at();
        self
    }

    /// The typed layer, or `None` for a name this build does not know.
    pub fn pcb_layer(&self) -> Option<PcbLayer> {
        parse_pcb_layer(&self.layer)
    }

    /// The kind that acts: `None` while the dimension has a kind this build
    /// does not know (`unknown_kind`). Every reader of the kind goes through
    /// here and skips on `None`: it draws, measures, edits, refits and
    /// outputs nothing.
    pub fn effective_kind(&self) -> Option<DimensionKind> {
        self.unknown_kind.is_none().then_some(self.kind)
    }

    /// Make this a dimension of `kind`; a kind this build did not know is
    /// replaced.
    pub fn set_kind(&mut self, kind: DimensionKind) {
        self.kind = kind;
        self.unknown_kind = None;
    }

    /// The measured distance in mm: along the points, across, up, the
    /// radius or the diameter, as the kind says; 0 when nothing is
    /// measured and for a kind whose value is not one length (an angle,
    /// a list or nothing: [`BoardDimension::value`]). The value as drawn
    /// is [`BoardDimension::value_text`].
    pub fn value_mm(&self) -> f64 {
        self.effective_kind()
            .and_then(|kind| kind.measure(self.start, self.end))
            .map_or(0.0, |(_, length)| length)
    }

    /// Every point of the dimension mapped by `f`: `start`, `end`, and the
    /// `vertex`, `origin` and `points` of the #2906 kinds. A move, a paste
    /// or any other transform of the dimension goes through here, so no
    /// point is left behind. `text_at` is relative to the line and stays.
    pub fn map_points(&mut self, mut f: impl FnMut(Point) -> Point) {
        self.start = f(self.start);
        self.end = f(self.end);
        for p in (self.vertex.iter_mut())
            .chain(self.origin.iter_mut())
            .chain(self.points.iter_mut())
        {
            *p = f(*p);
        }
    }

    /// How many of `DimensionDrawing::strokes` are extension lines, first:
    /// two for an aligned, horizontal, vertical or angular dimension, one
    /// more per further point of a baseline, none for the other kinds.
    pub fn extension_strokes(&self) -> usize {
        match self.effective_kind() {
            Some(
                DimensionKind::Aligned
                | DimensionKind::Horizontal
                | DimensionKind::Vertical
                | DimensionKind::Angular,
            ) => EXTENSION_STROKES,
            Some(DimensionKind::Baseline) => EXTENSION_STROKES + self.points.len(),
            _ => 0,
        }
    }

    /// How wide the stroke `index` of `DimensionDrawing::strokes` is drawn.
    pub fn stroke_width(&self, index: usize) -> f64 {
        if index < self.extension_strokes() {
            self.style.extension_width
        } else {
            self.line_width
        }
    }

    /// The side of `start`–`end` the dimension line stands on: 1 or -1.
    pub(crate) fn side(&self) -> f64 {
        if self.offset < 0.0 { -1.0 } else { 1.0 }
    }

    /// `text_at` for the value where Above puts it.
    pub fn above_text_at(&self) -> Point {
        let across = self.style.text_gap + self.text_height / 2.0;
        Point::new(0.0, self.side() * across)
    }

    /// The length of the value's text along its line.
    pub fn label_length(&self) -> f64 {
        self.text_length(&self.value_text())
    }

    /// The length of `text` written in the dimension's style, along its
    /// line; at least one character long.
    pub fn text_length(&self, text: &str) -> f64 {
        self.style.text_width * text.chars().count().max(1) as f64
    }

    /// What the dimension draws; `None` when it measures nothing (its
    /// points the same, or level for a horizontal or vertical one), a
    /// number in it is not finite or its text height is not above zero.
    /// A radial dimension draws its leader from the centre with one arrow
    /// on the circle and no extension lines. The #2906 kinds draw as
    /// `pcb_dimension_drawing` says. A kind this build does not know draws
    /// nothing (`None`).
    pub fn drawing(&self) -> Option<DimensionDrawing> {
        let kind = self.effective_kind()?;
        match kind {
            DimensionKind::Aligned
            | DimensionKind::Horizontal
            | DimensionKind::Vertical
            | DimensionKind::Radial => {}
            DimensionKind::Diameter => return self.diameter_drawing(),
            DimensionKind::CenterMark => return self.center_mark_drawing(),
            DimensionKind::Angular => return self.angular_drawing(),
            DimensionKind::Baseline => return self.baseline_drawing(),
            DimensionKind::Datum => return self.datum_drawing(),
            DimensionKind::Leader => return self.leader_drawing(),
        }
        let (along, length) = kind.measure(self.start, self.end)?;
        let style = &self.style;
        let numbers = [
            self.start.x,
            self.start.y,
            self.end.x,
            self.end.y,
            self.offset,
            self.text_height,
            self.text_at.x,
            self.text_at.y,
        ];
        let finite = numbers
            .iter()
            .chain(style.lengths().iter())
            .all(|v| v.is_finite());
        if !finite || self.text_height <= 0.0 {
            return None;
        }
        let normal = Point::new(-along.y, along.x);
        let side = self.side();
        let shift = |p: Point, by: Point, k: f64| Point::new(p.x + by.x * k, p.y + by.y * k);
        let is_radial = kind == DimensionKind::Radial;
        let offset = if is_radial { 0.0 } else { self.offset };
        // A horizontal or vertical line measures `end` brought level with
        // `start`; its extension line runs from `end` to that line.
        let levelled = matches!(kind, DimensionKind::Horizontal | DimensionKind::Vertical);
        let far = if levelled {
            shift(self.start, along, length)
        } else {
            self.end
        };

        let a = shift(self.start, normal, offset);
        let b = shift(far, normal, offset);
        let end_side = if levelled {
            let reach = (b.x - self.end.x) * normal.x + (b.y - self.end.y) * normal.y;
            if reach < 0.0 {
                -1.0
            } else if reach > 0.0 {
                1.0
            } else {
                side
            }
        } else {
            side
        };
        let mut strokes = Vec::new();
        if !is_radial {
            strokes.push((
                shift(self.start, normal, side * style.extension_offset),
                shift(a, normal, side * style.extension_overshoot),
            ));
            strokes.push((
                shift(self.end, normal, end_side * style.extension_offset),
                shift(b, normal, end_side * style.extension_overshoot),
            ));
        }
        let middle = Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        if style.text_position == DimensionTextPosition::Inline {
            // The line breaks around the value; none is left when the value
            // does not fit between the arrows.
            let reach = length / 2.0 - (self.label_length() / 2.0 + style.text_gap);
            if reach > 0.0 {
                strokes.push((a, shift(a, along, reach)));
                strokes.push((shift(b, along, -reach), b));
            }
        } else {
            strokes.push((a, b));
        }
        let half_width = style.arrow_width / 2.0;
        let wing = |tip: Point, inward: f64, k: f64| {
            shift(
                shift(tip, along, inward * style.arrow_length),
                normal,
                k * half_width,
            )
        };
        let mut filled_arrows = Vec::new();
        // A radial dimension's one arrow touches the circle.
        let tips: Vec<(Point, f64)> = if is_radial {
            vec![(b, -1.0)]
        } else {
            vec![(a, 1.0), (b, -1.0)]
        };
        for (tip, inward) in tips {
            match style.arrow_style {
                ArrowStyle::Open => {
                    strokes.push((tip, wing(tip, inward, 1.0)));
                    strokes.push((tip, wing(tip, inward, -1.0)));
                }
                ArrowStyle::Filled => {
                    filled_arrows.push([tip, wing(tip, inward, 1.0), wing(tip, inward, -1.0)]);
                }
                ArrowStyle::None => {}
            }
        }
        let text_at = match style.text_position {
            DimensionTextPosition::Above => self.above_text_at(),
            DimensionTextPosition::Inline => Point::new(0.0, 0.0),
            DimensionTextPosition::Manual => self.text_at,
        };
        let label_at = shift(shift(middle, along, text_at.x), normal, text_at.y);
        let label_rotation_deg = upright(along.y.atan2(along.x).to_degrees());
        Some(DimensionDrawing {
            strokes,
            filled_arrows,
            label_at,
            label_rotation_deg,
            value_mm: length,
            labels: vec![DimensionLabel {
                at: label_at,
                rotation_deg: label_rotation_deg,
                text: self.value_text(),
            }],
        })
    }
}

/// `degrees` turned half a turn when it would read upside down, into
/// `-90 < degrees <= 90`: text running straight down reads bottom to top.
pub(crate) fn upright(degrees: f64) -> f64 {
    if degrees > 90.0 {
        degrees - 180.0
    } else if degrees <= -90.0 {
        degrees + 180.0
    } else {
        degrees
    }
}

#[cfg(test)]
#[path = "pcb_dimension_tests.rs"]
mod tests;
