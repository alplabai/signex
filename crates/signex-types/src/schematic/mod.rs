use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::format::{UnknownColumns, UnknownFields};
use crate::property::SchematicProperty;

// ---------------------------------------------------------------------------
// Schematic text constants
// ---------------------------------------------------------------------------

/// Default schematic text height: 1.27 mm = 50 mils = 10 schematic pt.
pub const SCHEMATIC_TEXT_MM: f64 = 1.27;

/// Schematic font point → mm: 1 pt = 0.127 mm (10 pt = 1.27 mm).
pub const SCHEMATIC_PT_TO_MM: f64 = 0.127;

/// Schematic coarse grid step: 2.54 mm = 100 mils. Used as pin length,
/// bus-entry size, and any other default that snaps to the coarse grid.
/// Matches the long-standing EDA convention of 100-mil pin grids.
pub const GRID_MM: f64 = 2.54;

/// Default pin line length in mm (one coarse-grid step).
pub const PIN_LENGTH_MM: f64 = GRID_MM;

/// Default offset from pin body-end to pin name text anchor.
pub const PIN_NAME_OFFSET_MM: f64 = 0.508;

/// Camera scale value that maps to 100% zoom in schematic canvases.
pub const SCHEMATIC_ZOOM_100_SCALE: f32 = 3.0;

/// Selection overlay threshold under which we render a dot marker (px).
pub const SCHEMATIC_RENDER_SELECTION_MARKER_THRESHOLD_PX: f32 = 2.0;

/// Selection overlay dot marker radius (px).
pub const SCHEMATIC_RENDER_SELECTION_MARKER_RADIUS_PX: f32 = 5.5;

/// Selection overlay dot marker outline, screen-constant chrome (px).
pub const SCHEMATIC_SELECTION_MARKER_OUTLINE_PX: f32 = 1.4;

/// Selection overlay rectangle outline, screen-constant chrome (px).
pub const SCHEMATIC_SELECTION_RECT_OUTLINE_PX: f32 = 1.2;

/// Wire hit-test absolute minimum tolerance (mm).
pub const SCHEMATIC_HIT_WIRE_TOLERANCE_MM: f64 = 0.25;

/// Bus hit-test tolerance (mm).
pub const SCHEMATIC_HIT_BUS_TOLERANCE_MM: f64 = 0.55;

/// Junction render minimum radius (mm).
pub const SCHEMATIC_RENDER_JUNCTION_MIN_RADIUS_MM: f64 = 0.35;

/// No-connect marker half arm length (mm).
pub const SCHEMATIC_RENDER_NO_CONNECT_HALF_LEN_MM: f64 = 0.7;

/// No-connect marker minimum half arm length after scaling (px).
pub const SCHEMATIC_RENDER_NO_CONNECT_MIN_HALF_LEN_PX: f32 = 3.0;

/// Child sheet pin marker radius (px).
pub const SCHEMATIC_RENDER_CHILD_SHEET_PIN_RADIUS_PX: f32 = 3.0;

/// Drawing circle primitive minimum visible radius (px).
pub const SCHEMATIC_RENDER_DRAWING_MIN_CIRCLE_RADIUS_PX: f32 = 0.7;

/// Drawing arc primitive minimum visible radius (px).
pub const SCHEMATIC_RENDER_DRAWING_MIN_ARC_RADIUS_PX: f32 = 0.8;

// ---------------------------------------------------------------------------
// Point — schematic mm-space coordinate (f64). Copy-friendly.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const ZERO: Point = Point { x: 0.0, y: 0.0 };

    pub const fn new(x: f64, y: f64) -> Self {
        Point { x, y }
    }

    /// The point in the netlist's 1 µm integer key space: the one definition
    /// of "the same point" (`signex_net::pt_key` reads it; #388).
    #[must_use]
    pub fn um_key(&self) -> (i64, i64) {
        (
            (self.x * 1000.0).round() as i64,
            (self.y * 1000.0).round() as i64,
        )
    }
}

impl Default for Point {
    fn default() -> Self {
        Point::ZERO
    }
}

/// Circle through three non-collinear points — converts the Signex
/// (start, mid, end) arc storage into (center, radius) for rendering,
/// hit-testing, and the properties-panel arc editor. Returns `None` when
/// `a`, `b`, `c` are (numerically) collinear, i.e. no finite circumcircle
/// exists.
///
/// Canonical home for this math: it used to be copied into 4 call sites
/// with a drifted collinearity epsilon (1e-9 in three places, 1e-12 in a
/// fourth) — a determinant landing in (1e-12, 1e-9) was a valid arc to one
/// path and "degenerate" (silently falling back to a wrong center) to the
/// others. `1e-12` is the deliberate choice here: it's the tighter, safer
/// "still solvable" threshold — `d` only needs to be far enough from exact
/// zero that dividing by it doesn't blow up, and schematic coordinates are
/// small enough (mm-scale) that `1e-9` was rejecting perfectly good arcs.
pub fn circumcircle(a: Point, b: Point, c: Point) -> Option<(f64, f64, f64)> {
    let d = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
    if d.abs() < 1e-12 {
        return None;
    }
    let ux = ((a.x * a.x + a.y * a.y) * (b.y - c.y)
        + (b.x * b.x + b.y * b.y) * (c.y - a.y)
        + (c.x * c.x + c.y * c.y) * (a.y - b.y))
        / d;
    let uy = ((a.x * a.x + a.y * a.y) * (c.x - b.x)
        + (b.x * b.x + b.y * b.y) * (a.x - c.x)
        + (c.x * c.x + c.y * c.y) * (b.x - a.x))
        / d;
    let radius = ((a.x - ux).powi(2) + (a.y - uy).powi(2)).sqrt();
    Some((ux, uy, radius))
}

#[cfg(test)]
mod circumcircle_tests {
    use super::{Point, circumcircle};

    #[test]
    fn solves_a_simple_right_triangle() {
        let (cx, cy, r) = circumcircle(
            Point::new(0.0, 0.0),
            Point::new(2.0, 0.0),
            Point::new(0.0, 2.0),
        )
        .expect("non-collinear points must solve");
        assert!((cx - 1.0).abs() < 1e-9);
        assert!((cy - 1.0).abs() < 1e-9);
        assert!((r - 2.0_f64.sqrt()).abs() < 1e-9);
    }

    #[test]
    fn rejects_exactly_collinear_points() {
        assert!(
            circumcircle(
                Point::new(0.0, 0.0),
                Point::new(1.0, 0.0),
                Point::new(2.0, 0.0),
            )
            .is_none()
        );
    }

    /// Regression for the drifted-epsilon bug: a near-collinear triangle
    /// whose determinant falls in (1e-12, 1e-9) is a solvable arc under
    /// the canonical `1e-12` threshold, but was silently treated as
    /// degenerate by the three call sites that used `1e-9`.
    #[test]
    fn solves_near_collinear_triangle_in_the_drifted_epsilon_band() {
        let a = Point::new(0.0, 0.0);
        let c = Point::new(2.0, 0.0);
        // d = 2*(a.x*(b.y-c.y) + b.x*(c.y-a.y) + c.x*(a.y-b.y))
        //   = 2*(0 + 0 + 2*(0 - b.y)) = -4*b.y
        // Solve for a b.y that puts |d| strictly inside (1e-12, 1e-9).
        let b = Point::new(1.0, 2e-10);
        let d = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
        assert!(
            d.abs() > 1e-12 && d.abs() < 1e-9,
            "test setup must land in the drifted-epsilon band, got |d|={}",
            d.abs()
        );
        let (cx, cy, r) = circumcircle(a, b, c)
            .expect("canonical 1e-12 epsilon must solve determinants in (1e-12, 1e-9)");
        // The tiny denominator amplifies the numerator, so bound the result:
        // it must stay finite (no inf/NaN blow-up), and a near-collinear
        // triangle has a huge-but-bounded circumradius — here ~2.5e9 for a
        // 2e-10 bulge over a chord of 2.
        assert!(
            cx.is_finite() && cy.is_finite() && r.is_finite(),
            "near-collinear solve must stay finite, got ({cx}, {cy}, {r})"
        );
        assert!(
            (1e8..1e12).contains(&r),
            "near-collinear circumradius should be large but bounded, got r={r}"
        );
    }
}

// ---------------------------------------------------------------------------
// SymbolTransform — Y-up library → Y-down schematic placement
// ---------------------------------------------------------------------------
//
// HI-19: shared between `signex-render` (folds parent transform into pin /
// field positions at draw time) and `signex-engine` (computes per-symbol
// world-space coordinates for hit-testing, autoplace, ERC). Lives here so
// both crates use ONE implementation; previously `signex-render` had a
// public `SymbolTransform::apply` and `signex-engine` had a private
// `transform_local_point` that recomputed the same math, opening the door
// to silent divergence on any future handedness or mirror-compose change.

/// World-space placement of a parent symbol — used when folding a
/// child element's library-space rotation/mirror with the parent's
/// transform.
///
/// The transform is `Y-up library` → `Y-down schematic`: a library-space
/// pin at `(0, +pin_length)` lands at world position `(0, -pin_length)`
/// relative to the parent body when the parent has no rotation or mirror.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SymbolTransform {
    pub origin: Point,
    pub rotation_deg: f64,
    pub mirror_x: bool,
    pub mirror_y: bool,
}

impl SymbolTransform {
    /// Build from a placed `Symbol`.
    #[inline]
    pub fn from_symbol(symbol: &Symbol) -> Self {
        Self {
            origin: symbol.position,
            rotation_deg: symbol.rotation,
            mirror_x: symbol.mirror_x,
            mirror_y: symbol.mirror_y,
        }
    }

    /// Apply transform to a library-space point.
    #[must_use]
    pub fn apply(&self, local: Point) -> Point {
        let x = local.x;
        let y = -local.y;
        let rad = -self.rotation_deg.to_radians();
        let cos = rad.cos();
        let sin = rad.sin();
        let mut rx = x * cos - y * sin;
        let mut ry = x * sin + y * cos;
        if self.mirror_y {
            rx = -rx;
        }
        if self.mirror_x {
            ry = -ry;
        }
        Point::new(rx + self.origin.x, ry + self.origin.y)
    }

    /// Compose a child rotation (degrees, counter-clockwise positive on
    /// screen, the same convention as `Symbol::rotation`) with the parent's
    /// rotation + mirror so the rendered angle ends up correct.
    #[must_use]
    pub fn apply_angle(&self, child_deg: f64) -> f64 {
        let mut r = self.rotation_deg + child_deg;
        if self.mirror_x {
            r = -r + 180.0;
        }
        if self.mirror_y {
            r = -r;
        }
        r.rem_euclid(360.0)
    }
}

// ---------------------------------------------------------------------------
// Alignment enums
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HAlign {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VAlign {
    Top,
    #[default]
    Center,
    Bottom,
}

// ---------------------------------------------------------------------------
// Fill
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FillType {
    #[default]
    None,
    Outline,
    Background,
}

// ---------------------------------------------------------------------------
// Pin types — Signex-curated, not derived from any specific EDA enum.
// See crates/signex-types/docs/pin-design.md for the rationale behind
// every variant choice (size, boundaries, names).
// ---------------------------------------------------------------------------

/// Pin electrical role.
///
/// Curated 14-variant set spanning generic digital pins, power pins,
/// open-drain polarity-tagged outputs, plus Signex-original additions
/// (`GroundReference`, `Differential`, `Clock`) that don't appear in
/// other EDA tools' enums.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PinDirection {
    /// Drives signal in.
    Input,
    /// Drives signal out.
    Output,
    /// Drives signal both ways depending on context.
    Bidirectional,
    /// Tri-statable output — can be high-Z.
    ThreeStatable,
    /// Passive electrical (resistor / capacitor / inductor terminal).
    Passive,
    /// Power supply input pin.
    PowerInput,
    /// Power supply output pin (regulator output, battery positive, etc.).
    PowerOutput,
    /// Ground reference — Signex-original, distinguishes ground from generic power.
    GroundReference,
    /// Open-drain / open-collector, active-low output.
    OpenDrainLow,
    /// Open-drain / open-emitter, active-high output.
    OpenDrainHigh,
    /// Differential pair member — Signex-original (HSD-friendly).
    Differential,
    /// Clock pin — Signex-original (modeled as a direction, not a shape).
    Clock,
    /// Pin must remain unconnected (manufacturer-marked NC).
    DoNotConnect,
    /// Author has not classified the pin yet (default for new pins);
    /// collapses what other EDA tools sometimes split into "free" vs
    /// "unspecified".
    #[default]
    Unclassified,
}

impl PinDirection {
    /// The electrical type as shown to the user.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Input => "Input",
            Self::Output => "Output",
            Self::Bidirectional => "Bidirectional",
            Self::ThreeStatable => "Tri-state",
            Self::Passive => "Passive",
            Self::PowerInput => "Power input",
            Self::PowerOutput => "Power output",
            Self::GroundReference => "Ground",
            Self::OpenDrainLow => "Open drain (low)",
            Self::OpenDrainHigh => "Open drain (high)",
            Self::Differential => "Differential",
            Self::Clock => "Clock",
            Self::DoNotConnect => "Do not connect",
            Self::Unclassified => "Unclassified",
        }
    }
}

/// Pin graphic decoration on the symbol pin tip.
///
/// 7 variants — drops the per-direction "low" shape modifiers that
/// other EDA tools include (since `PinDirection`'s `OpenDrainLow` /
/// `OpenDrainHigh` carry that information already). Adds Schmitt /
/// Hysteresis as Signex-original variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PinShapeStyle {
    Plain,
    InvertedBubble,
    ClockTriangle,
    InvertedClockBubble,
    HysteresisInput,
    HysteresisOutput,
    Schmitt,
}

// ---------------------------------------------------------------------------
// Label type
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LabelType {
    Net,
    Global,
    Hierarchical,
    Power,
}

// ---------------------------------------------------------------------------
// Text property (for reference/value fields)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextProp {
    pub position: Point,
    pub rotation: f64,
    pub font_size: f64,
    /// Font family the author chose for this text, `None` to inherit the
    /// sheet default (see [`crate::font`]). Never rewritten when the family
    /// is not installed: resolution happens at render time only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    /// Bold and italic (#4394); plain is not written.
    #[serde(default, skip_serializing_if = "TextStyle::is_plain")]
    pub style: TextStyle,
    #[serde(default)]
    pub justify_h: HAlign,
    #[serde(default)]
    pub justify_v: VAlign,
    #[serde(default)]
    pub hidden: bool,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SymbolInstance {
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub reference: String,
    #[serde(default = "default_unit")]
    pub unit: u32,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SheetInstance {
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub page: String,
}

// ---------------------------------------------------------------------------
// LibSymbol & graphics
// ---------------------------------------------------------------------------

/// A graphic primitive inside a library symbol, tagged with unit and body-style
/// so the renderer can filter to only draw the correct unit for each instance.
///
/// - `unit == 0`       → common to ALL units (always rendered)
/// - `unit == N`       → only rendered for symbol instances with `unit = N`
/// - `body_style == 0` → common to all body styles (normal + De Morgan)
/// - `body_style == 1` → normal body style (default)
/// - `body_style == 2` → De Morgan body style
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibGraphic {
    #[serde(default)]
    pub unit: u32,
    #[serde(default = "default_body_style")]
    pub body_style: u32,
    pub graphic: Graphic,
    /// The Symbol Editor's explicit No fill or fill colour (#2511, #2512);
    /// written only when set. An explicit No fill makes the sheet
    /// `snxsch/1.7` (`format::sch_token`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authored_fill: Option<AuthoredFill>,
}

/// A pin inside a library symbol, tagged with unit and body-style.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibPin {
    #[serde(default)]
    pub unit: u32,
    #[serde(default = "default_body_style")]
    pub body_style: u32,
    pub pin: Pin,
}

fn default_body_style() -> u32 {
    1
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibSymbol {
    pub id: String,
    #[serde(default)]
    pub reference: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub footprint: String,
    #[serde(default)]
    pub datasheet: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub keywords: String,
    #[serde(default)]
    pub fp_filters: String,
    #[serde(default = "default_true")]
    pub in_bom: bool,
    #[serde(default = "default_true")]
    pub on_board: bool,
    #[serde(default = "default_true")]
    pub in_pos_files: bool,
    #[serde(default)]
    pub duplicate_pin_numbers_are_jumpers: bool,
    #[serde(default)]
    pub graphics: Vec<LibGraphic>,
    #[serde(default)]
    pub pins: Vec<LibPin>,
    #[serde(default = "default_true")]
    pub show_pin_numbers: bool,
    #[serde(default = "default_true")]
    pub show_pin_names: bool,
    #[serde(default)]
    pub pin_name_offset: f64,
}

impl LibSymbol {
    /// Distance from a pin's body end to its name text, mm. A library that
    /// stores none (`pin_name_offset` of 0) gets [`PIN_NAME_OFFSET_MM`], so
    /// the name never lands on the pin's own wire.
    pub fn name_offset_mm(&self) -> f64 {
        if self.pin_name_offset > 0.01 {
            self.pin_name_offset
        } else {
            PIN_NAME_OFFSET_MM
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Graphic {
    Polyline {
        points: Vec<Point>,
        #[serde(default)]
        width: f64,
        #[serde(default)]
        fill: FillType,
    },
    Rectangle {
        start: Point,
        end: Point,
        #[serde(default)]
        width: f64,
        #[serde(default)]
        fill: FillType,
    },
    Circle {
        center: Point,
        radius: f64,
        #[serde(default)]
        width: f64,
        #[serde(default)]
        fill: FillType,
    },
    Arc {
        start: Point,
        mid: Point,
        end: Point,
        #[serde(default)]
        width: f64,
        #[serde(default)]
        fill: FillType,
    },
    Text {
        text: String,
        position: Point,
        #[serde(default)]
        rotation: f64,
        #[serde(default)]
        font_size: f64,
        #[serde(default)]
        bold: bool,
        #[serde(default)]
        italic: bool,
        /// The text's own font family (#4401); `None` is the default face.
        /// Makes the sheet `snxsch/1.20` (`format::sch_token`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        font_family: Option<String>,
        #[serde(default)]
        justify_h: HAlign,
        #[serde(default)]
        justify_v: VAlign,
    },
    TextBox {
        text: String,
        position: Point,
        #[serde(default)]
        rotation: f64,
        size: Point,
        #[serde(default)]
        font_size: f64,
        #[serde(default)]
        bold: bool,
        #[serde(default)]
        italic: bool,
        #[serde(default)]
        width: f64,
        #[serde(default)]
        fill: FillType,
    },
    /// Cubic bezier: control points [p0, c1, c2, p3]
    Bezier {
        /// Exactly 4 control points: start, cp1, cp2, end
        points: Vec<Point>,
        #[serde(default)]
        width: f64,
        #[serde(default)]
        fill: FillType,
    },
    /// A picture (#4367), the sheet image's fields in library space: see
    /// `symbol_image` for its frame and docs/SCHEMATIC_IMAGES.md, "Images in
    /// library symbols".
    Image(SchImage),
}

// ---------------------------------------------------------------------------
// Pin
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pin {
    pub direction: PinDirection,
    pub shape_style: PinShapeStyle,
    /// A second inside-edge mark `shape_style` has no room for (#3229).
    /// Written only when set: a file without one keeps its bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inside_mark: Option<PinInsideMark>,
    pub position: Point,
    #[serde(default)]
    pub rotation: f64,
    #[serde(default)]
    pub length: f64,
    #[serde(default)]
    pub name: String,
    /// The pin's designator as written: one pad, or several separated by
    /// commas (`1,10`, #4424); [`Pin::pads`] reads them.
    #[serde(default)]
    pub number: String,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default = "default_true")]
    pub name_visible: bool,
    #[serde(default = "default_true")]
    pub number_visible: bool,
}

// ---------------------------------------------------------------------------
// Symbol instance
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Symbol {
    pub uuid: Uuid,
    pub lib_id: String,
    /// Key of the embedded body this symbol draws with (`lib_symbols`), a
    /// version of the library symbol `lib_id` names. Empty: drawn by
    /// `lib_id`. See `lib_symbol_version`.
    #[serde(default)]
    pub body_ref: String,
    #[serde(default)]
    pub reference: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub footprint: String,
    #[serde(default)]
    pub datasheet: String,
    pub position: Point,
    #[serde(default)]
    pub rotation: f64,
    #[serde(default)]
    pub mirror_x: bool,
    #[serde(default)]
    pub mirror_y: bool,
    #[serde(default = "default_unit")]
    pub unit: u32,
    /// Which body of the library symbol this instance shows. `Alternate`
    /// (De Morgan) only takes effect when the library symbol has one for
    /// `unit`; otherwise the normal body is drawn and wired.
    #[serde(default)]
    pub body_style: BodyStyle,
    #[serde(default)]
    pub is_power: bool,
    pub ref_text: Option<TextProp>,
    pub val_text: Option<TextProp>,
    /// Texts of other parameters on the sheet (#4070, `field_text`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub field_texts: Vec<SymbolFieldText>,
    #[serde(default)]
    pub fields_autoplaced: bool,
    /// `true` when the user has manually placed at least one field on
    /// this symbol; the autoplacer will skip the symbol so user
    /// positioning is never silently overwritten on a subsequent
    /// rotate / mirror. Set when a field is dragged or has its
    /// rotation manually edited.
    #[serde(default)]
    pub fields_user_placed: bool,
    #[serde(default)]
    pub dnp: bool,
    #[serde(default = "default_true")]
    pub in_bom: bool,
    #[serde(default = "default_true")]
    pub on_board: bool,
    #[serde(default)]
    pub exclude_from_sim: bool,
    #[serde(default)]
    pub locked: bool,
    /// A net tie (#1277): the part joins two named nets on purpose, which
    /// stay two nets, and its board footprint is a copper bridge that DRC
    /// allows. See `docs/NET_TIES.md`.
    #[serde(default)]
    pub net_tie: bool,
    #[serde(default)]
    pub fields: HashMap<String, String>,
    #[serde(default)]
    pub custom_properties: Vec<SchematicProperty>,
    #[serde(default)]
    pub pin_uuids: HashMap<String, Uuid>,
    #[serde(default)]
    pub instances: Vec<SymbolInstance>,

    // ─────────────────────────────────────────────────────────────────────
    // v0.9 §3.5 — schematic-side library pinning
    //
    // When a Symbol is placed from a `*.snxlib/` row (Library panel /
    // picker), the dispatcher tags it with the row's identity + version
    // so re-opening the schematic can detect drift against the library's
    // current row version.  All three fields are `#[serde(default)]` so
    // legacy `.snxsch` files (and any sheet imported from a foreign
    // format that has no notion of a Signex library) load cleanly with
    // `library_id = None`, `row_id = None`, `version = ""`.
    // ─────────────────────────────────────────────────────────────────────
    /// Source library for this placed Symbol.  `None` for sheets imported
    /// from a foreign format, hand-built primitives, or any Symbol that
    /// wasn't placed via a `.snxlib` row.
    #[serde(default)]
    pub library_id: Option<Uuid>,
    /// Row identity inside the source library — points at the
    /// `ComponentRow.row_id` so renaming the row's `internal_pn` doesn't
    /// break placement.  `None` whenever `library_id` is `None`.
    #[serde(default)]
    pub row_id: Option<Uuid>,
    /// Pinned row version at place-time (semver-style, e.g. `"1.0.2"`).
    /// Empty for un-pinned placements.  The Library Updates dialog
    /// (`v0.9-snxlib-as-file-plan.md` §3.5) compares this to the row's
    /// current `ComponentRow.version` on schematic open.
    #[serde(default)]
    pub library_version: String,
    /// The row values this part last agreed with (see [`RowStamp`]); `None`
    /// for a part that predates the stamp or has no row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library_stamp: Option<RowStamp>,
    /// Keys in this symbol's `[extras.symbols.<uuid>]` table that this
    /// build does not recognise, kept so a save re-emits them. Empty for
    /// every file written by this build.
    #[serde(default, skip_serializing_if = "UnknownFields::is_empty")]
    pub unknown: UnknownFields,
    /// TSV columns this build does not recognise, kept per row so a
    /// save re-emits them (see [`UnknownColumns`]).
    #[serde(default, skip_serializing_if = "UnknownColumns::is_empty")]
    pub unknown_columns: UnknownColumns,
}

fn default_unit() -> u32 {
    1
}

/// Blank symbol at the origin with a nil uuid; serde defaults elsewhere
/// (`unit` 1, `in_bom` and `on_board` true). For fixtures and partial
/// literals; production code builds symbols exhaustively and mints real uuids.
impl Default for Symbol {
    fn default() -> Self {
        Self {
            uuid: Uuid::nil(),
            lib_id: String::new(),
            body_ref: String::new(),
            reference: String::new(),
            value: String::new(),
            footprint: String::new(),
            datasheet: String::new(),
            position: Point::default(),
            rotation: 0.0,
            mirror_x: false,
            mirror_y: false,
            unit: default_unit(),
            body_style: BodyStyle::Normal,
            is_power: false,
            ref_text: None,
            val_text: None,
            field_texts: Vec::new(),
            fields_autoplaced: false,
            fields_user_placed: false,
            dnp: false,
            in_bom: true,
            on_board: true,
            exclude_from_sim: false,
            locked: false,
            net_tie: false,
            fields: HashMap::new(),
            custom_properties: Vec::new(),
            pin_uuids: HashMap::new(),
            instances: Vec::new(),
            library_id: None,
            row_id: None,
            library_version: String::new(),
            library_stamp: None,
            unknown: UnknownFields::default(),
            unknown_columns: UnknownColumns::default(),
        }
    }
}

// ---------------------------------------------------------------------------
// Wiring primitives
mod authored_fill;
pub use authored_fill::AuthoredFill;
mod body_fill;
pub use body_fill::{BodyFillShape, default_body_fill_shapes};
mod body_style;
mod body_text_family;
pub use body_style::{BODY_ALTERNATE, BODY_COMMON, BODY_NORMAL, BodyStyle, item_shown, shown_on};
mod bus_entry;
pub use bus_entry::*;
mod bus_name;
pub use bus_name::*;
mod bus_style;
mod field_anchor;
mod field_style;
mod field_text;
mod instance_path;
pub use field_anchor::FieldAnchors;
pub use field_style::{field_effective_style, readable_text_style};
pub use field_text::SymbolFieldText;
pub use instance_path::InstancePath;

mod lib_symbol_version;
pub use lib_symbol_version::{BodyRefCollision, lib_id_of_body_ref};
mod parts;
pub use parts::*;
#[cfg(test)]
mod item_anchor_tests;
#[cfg(test)]
mod lib_symbol_version_tests;
mod row_stamp;
#[cfg(test)]
mod row_stamp_tests;
#[cfg(test)]
mod um_key_tests;
pub use row_stamp::{
    LinkStamp, RowStamp, StampField, StampValues, Theirs, Verdict, base_of, resolve,
};
mod label_name;
pub use label_name::{join_key_or_self, net_join_key, net_label_name, same_net_name};
mod library_sheet;
pub use library_sheet::LibrarySheetLink;
mod port_flag;
pub use port_flag::*;
mod net_params;
mod pin_map;
mod pin_token;
pub use net_params::{NetParameter, merge_net_parameters};
pub use pin_map::{PinMapping, PinMatchedBy, PinPair, map_pins, pin_key};
mod directive;
#[cfg(test)]
mod directive_tests;
pub use directive::{
    ALL_ERC_RULES, DIFF_PAIR_SUFFIXES, DirectiveKind, SchDirective, diff_pair_base,
    parse_erc_exclusions,
};
pub use directive::{
    BlanketBoardPour, BlanketPour, DIFF_PAIR_SUFFIX_PAIRS, DiffPairHalves, DirectiveDisplay,
    NetRules, diff_pair_candidates, diff_pair_halves, diff_pair_halves_present,
};
mod directive_look;
pub use directive_look::FlagDirection;
mod directive_flag;
pub use directive_flag::{
    DIRECTIVE_FLAG_LINE_MM, DIRECTIVE_FLAG_PAD_MM, DIRECTIVE_FLAG_TEXT_MM, DirectiveFlag,
    directive_flag, directive_flag_line_origin, directive_flag_lines,
};
mod directive_drawing;
#[cfg(test)]
mod directive_drawing_tests;
pub use directive_drawing::{DirectiveDrawing, DirectiveText, directive_drawing};
mod no_erc;
pub use no_erc::{NoErcDirective, canonical_no_erc_rules, no_erc_rules_suppress};
mod not_fitted;
pub use not_fitted::{
    NOT_FITTED_CROSS_WIDTH_SCALE, NOT_FITTED_PAPER_SHARE, greyed_ink, not_fitted_cross,
};
mod not_fitted_style;
pub use not_fitted_style::{
    NOT_FITTED_BADGE_TEXT_MM, NotFittedBadge, NotFittedStyle, aabb_edges, not_fitted_badge_anchor,
    not_fitted_outline,
};
mod note_format;
pub use note_format::{RICH_NOTE_TYPST_RELEASE, TextNoteFormat};
mod text_style;
pub use text_style::TextStyle;
mod sheet_text_font;
pub use sheet_text_font::SheetTextFont;
mod rich_note_layout;
pub use rich_note_layout::{
    DEFAULT_NOTE_HEIGHT_MM, DEFAULT_NOTE_WIDTH_MM, MIN_NOTE_EDGE_MM, NoteFrame, NoteSize,
    RichNoteLayout,
};
mod selected_objects;
pub use selected_objects::selected_objects;
mod border;
pub use border::LAYOUT_TOUCH_MM;
mod sheet;
pub use sheet::*;
mod sheet_entry_shape;
pub use sheet_entry_shape::*;
mod font_uses;
pub use font_uses::{FontUses, TextAsk, drawn_text_asks, text_asks};
#[cfg(test)]
mod font_uses_tests;
mod sheet_frame;
pub use sheet_frame::{MAX_ZONES, SheetFrameSettings, UnreadFrameValue};
pub(crate) use sheet_frame::{SHEET_FRAME_KEYS, StoredRead};
mod sheet_page;
pub use sheet_page::{PageFormatMode, PageOrigin, SheetPageSettings, paper_height_mm};
mod defaults;
mod sheet_size;
mod stroke;
mod wire_width;
pub use defaults::{
    SCHEMATIC_DEFAULT_FONT, SCHEMATIC_DEFAULT_TEXT_SIZE_PT, SchematicDefaults, is_set_width,
};
pub use sheet_size::{MAX_PAGE_EDGE_MM, MIN_CUSTOM_EDGE_MM, SheetOrientation, SheetSize};
pub use stroke::*;
pub use wire_width::WireWidthPreset;
mod hotspot;
pub use hotspot::{
    DEFAULT_SHEET_GRID_MM, MoveHotspots, SCHEMATIC_HOTSPOT_RADIUS_MM, hotspot_capture_radius,
    snap_move_to_hotspot, snap_to_grid, snap_to_hotspot,
};
mod junction_color;
pub use junction_color::junction_wire_colors;
mod power_port_symbol;
pub use power_port_symbol::{
    PowerPortStyle, power_port_graphics, power_port_lib_symbol, power_port_value_field,
    power_port_value_field_for,
};
mod power_port_text;
pub use power_port_text::power_port_value_text;
mod pin_pick;
pub use pin_pick::{
    PickedPin, PinLine, SCHEMATIC_PIN_PICK_TOLERANCE_MM, SCHEMATIC_PIN_PICK_TOLERANCE_PX,
    pin_pick_tolerance_mm, symbol_pin_at, symbol_pin_line,
};
mod pin_labels;
pub use pin_labels::{
    PIN_NUMBER_ALONG_RATIO, PIN_NUMBER_OFFSET_MM, PinLabel, PinLabelKind, PinTextLayout,
    lower_pin_labels, pin_text_layout,
};
mod pin_glyphs;
pub use pin_glyphs::PIN_GLYPH_HALF_MM;
mod pin_inside_mark;
pub use pin_inside_mark::PinInsideMark;
#[cfg(test)]
mod pin_inside_mark_tests;
mod pin_pads;
pub use pin_pads::{designator_pads, pad_list};
mod pin_marks;
#[cfg(test)]
mod pin_pads_tests;
pub use pin_marks::{
    PIN_BUBBLE_RADIUS_MM, PIN_CLOCK_DEPTH_MM, PIN_CLOCK_HALF_WIDTH_MM,
    PIN_HYSTERESIS_HALF_HEIGHT_MM, PinMark,
};
mod symbol_geometry;
mod text_extents;
mod text_widths;
pub use symbol_geometry::{
    SymbolPrimitive, arc_polyline, body_bounds, instance_pins, lower_placed_symbol, lower_symbol,
    marked_body_bounds, pin_direction, pin_outward, pin_tips, primitives_bounds,
    primitives_bounds_in, segment_crosses_interior, symbol_crossed_by, text_aabb, text_aabb_lines,
    text_aabb_with_width, text_height_mm,
};
pub use text_extents::{
    StoredTextExtent, TextExtents, TextProbe, decide_width_mm, face_is_available, probes, text_hash,
};
pub use text_widths::{MeasuredText, TextField, TextWidths};
mod harness;
#[cfg(test)]
mod harness_tests;
pub use harness::{
    DEFAULT_HARNESS_ENTRY_PITCH_MM, HARNESS_TIP_MM, HarnessConnector, HarnessDefinition,
    HarnessDefinitionEntry, HarnessEntry, HarnessWire, SheetHarness,
};
mod union;
pub use union::{SchUnion, union_member_kinds};
mod curve_shape;
#[cfg(test)]
mod curve_shape_tests;
mod drawing_bezier;
mod drawing_curve;
mod drawing_dimension;
mod drawing_ops;
mod sch_table;
pub use curve_shape::{
    CurveShape, CurveTool, MIN_CURVE_SIZE_MM, angle_deg, max_corner_radius, point_on_ellipse,
};
pub use drawing_bezier::{
    BEZIER_FLATTEN_SEGMENTS, LINE_END_ARROW_HALF_WIDTH_MM, LINE_END_ARROW_LENGTH_MM, LineEnds,
    SchBezier,
};
pub use drawing_curve::SchCurve;
pub use drawing_dimension::{
    DIMENSION_MAX_PRECISION, DIMENSION_TEXT_MM, DimensionArrows, DimensionDirection,
    DimensionGeometry, DimensionUnits, SchDimension,
};
pub use sch_table::{
    PinSort, SchTable, TABLE_ADVANCE_EM, TABLE_HEADER_TINT_SHARE, TABLE_TITLE_GAP_EM, TableBorders,
    TableCell, TableColumn, TableLayout, TableRefresh, TableSource, TableStyle, pin_columns,
    power_net_names, sheet_columns, table_header_fill,
};
#[cfg(test)]
mod drawing_kinds_tests;
mod sch_image;
pub use sch_image::{
    IMAGE_MAX_BORDER_MM, SchImage, border_width_holds, first_size_mm, free_area_mm,
};
mod symbol_image;
pub use symbol_image::{PlacedSymbolImage, picture_frame, symbol_images};
mod sch_timing;
#[cfg(test)]
mod sch_timing_tests;
#[cfg(test)]
mod symbol_image_tests;
pub use sch_timing::{
    LaneBinding, SchTimingDiagram, TIMING_SCALE_FULL_PERCENT, TIMING_SCALE_MAX_PERCENT,
    TIMING_SCALE_MIN_PERCENT, timing_point_on_sheet,
};
mod sch_image_edit;
pub use sch_image_edit::{
    IMAGE_MAX_EDGE_MM, ImageEdit, ImageEditRefusal, ImageHandle, resized_by_handle,
};
mod repeat;
#[cfg(test)]
mod repeat_tests;
#[cfg(test)]
mod sch_image_edit_tests;
#[cfg(test)]
mod sch_image_tests;
pub use repeat::{
    ChannelFormatError, ChannelOccurrence, ChannelRepeat, MAX_CHANNELS, RepeatStack, StackLayer,
    channel_alpha, check_format, entry_port_name, renamed_entry, repeated_entry_name,
    sheet_entry_port, sheet_entry_renamed,
};
mod harness_ops;
pub use harness_ops::*;
mod shape_grips;
pub use shape_grips::{BoxSide, ShapeGrip};

#[cfg(test)]
mod default_tests;

#[cfg(test)]
mod symbol_transform_tests {
    use super::{Point, SymbolTransform};

    fn xform(rotation_deg: f64, mirror_x: bool, mirror_y: bool) -> SymbolTransform {
        SymbolTransform {
            origin: Point::ZERO,
            rotation_deg,
            mirror_x,
            mirror_y,
        }
    }

    fn assert_pt(got: Point, ex: f64, ey: f64) {
        assert!(
            (got.x - ex).abs() < 1e-9 && (got.y - ey).abs() < 1e-9,
            "expected ({ex}, {ey}), got ({}, {})",
            got.x,
            got.y
        );
    }

    #[test]
    fn identity_flips_library_y_up_to_schematic_y_down() {
        // No rotation or mirror: the only change is the Y axis flip
        // (library Y-up → schematic Y-down); X passes through.
        let t = xform(0.0, false, false);
        assert_pt(t.apply(Point::new(0.0, 10.0)), 0.0, -10.0);
        assert_pt(t.apply(Point::new(10.0, 0.0)), 10.0, 0.0);
    }

    #[test]
    fn origin_translates_the_result() {
        let t = xform(0.0, false, false);
        let t = SymbolTransform {
            origin: Point::new(5.0, 5.0),
            ..t
        };
        assert_pt(t.apply(Point::new(10.0, 0.0)), 15.0, 5.0);
    }

    #[test]
    fn rotation_90_turns_the_axes() {
        let t = xform(90.0, false, false);
        assert_pt(t.apply(Point::new(10.0, 0.0)), 0.0, -10.0);
        assert_pt(t.apply(Point::new(0.0, 10.0)), -10.0, 0.0);
    }

    #[test]
    fn mirror_x_flips_the_y_output_mirror_y_flips_the_x() {
        assert_pt(
            xform(0.0, true, false).apply(Point::new(0.0, 10.0)),
            0.0,
            10.0,
        );
        assert_pt(
            xform(0.0, false, true).apply(Point::new(10.0, 0.0)),
            -10.0,
            0.0,
        );
    }

    #[test]
    fn rotation_and_mirror_compose() {
        // A 90°-rotated, X-mirrored symbol: a pin at (2.54, 0) projects to
        // (0, 2.54) — the placement exercised by the netlist equivalence gate.
        let t = xform(90.0, true, false);
        assert_pt(t.apply(Point::new(2.54, 0.0)), 0.0, 2.54);
    }

    #[test]
    fn apply_angle_folds_rotation_and_mirror() {
        assert!((xform(0.0, false, false).apply_angle(90.0) - 90.0).abs() < 1e-9);
        assert!((xform(90.0, false, false).apply_angle(0.0) - 90.0).abs() < 1e-9);
        // mirror_x: r = -(rot + child) + 180.
        assert!((xform(0.0, true, false).apply_angle(30.0) - 150.0).abs() < 1e-9);
        // mirror_y: r = -(rot + child), wrapped into [0, 360).
        assert!((xform(0.0, false, true).apply_angle(30.0) - 330.0).abs() < 1e-9);
    }
}
