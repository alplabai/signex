//! What a footprint sketch bake left out or changed, as data. The bake says
//! what happened and with which values; the app words each warning from its
//! message catalog (#2571), so this crate carries no UI text. The texts the
//! app renders are in `signex-i18n`'s `sketch_warnings.ftl`.

use signex_expr::ExprError;
use signex_sketch::array::ArrayId;
use signex_sketch::id::SketchEntityId;
use signex_types::pcb::Point;
use signex_types::pcb_layer::PcbLayer;
use signex_types::pcb_pad_shape::PadShapeFault;

use crate::profile::TraceError;

/// The closed-profile attribute a warning is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProfileAttr {
    Courtyard,
    Keepout,
    Cutout,
    Pour,
    MaskOpening,
    MaskExclude,
    PasteAperture,
    /// A profile set to Bake as: Pad (mockup row 219).
    Pad,
}

impl ProfileAttr {
    pub const ALL: [ProfileAttr; 8] = [
        ProfileAttr::Courtyard,
        ProfileAttr::Keepout,
        ProfileAttr::Cutout,
        ProfileAttr::Pour,
        ProfileAttr::MaskOpening,
        ProfileAttr::MaskExclude,
        ProfileAttr::PasteAperture,
        ProfileAttr::Pad,
    ];

    /// The attribute's type name in the sketch model, which the entity
    /// warnings name.
    pub const fn type_name(self) -> &'static str {
        match self {
            ProfileAttr::Courtyard => "CourtyardAttr",
            ProfileAttr::Keepout => "KeepoutAttr",
            ProfileAttr::Cutout => "BoardCutoutAttr",
            ProfileAttr::Pour => "PourAttr",
            ProfileAttr::MaskOpening => "MaskOpeningAttr",
            ProfileAttr::MaskExclude => "MaskExcludeAttr",
            ProfileAttr::PasteAperture => "PasteApertureAttr",
            ProfileAttr::Pad => "PadAttr",
        }
    }
}

/// The kind of array a pattern warning names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArrayLabel {
    Linear,
    Grid,
    Polar,
    /// An array that repeats another pattern.
    Linked,
}

impl ArrayLabel {
    pub const ALL: [ArrayLabel; 4] = [
        ArrayLabel::Linear,
        ArrayLabel::Grid,
        ArrayLabel::Polar,
        ArrayLabel::Linked,
    ];
}

/// The count expression of an array that did not resolve to a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CountField {
    Count,
    Nx,
    Ny,
}

impl CountField {
    pub const ALL: [CountField; 3] = [CountField::Count, CountField::Nx, CountField::Ny];

    /// The expression's field name in the sketch model.
    pub const fn field_name(self) -> &'static str {
        match self {
            CountField::Count => "count_expr",
            CountField::Nx => "nx_expr",
            CountField::Ny => "ny_expr",
        }
    }
}

/// What a pattern of a pad is: a plain array of a kind, or a pattern of a
/// pattern or a mirror.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PatternLabel {
    Array(ArrayLabel),
    Pattern,
}

/// The entity kind a source is named by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SourceKind {
    Point,
    Line,
    Arc,
    Circle,
}

impl SourceKind {
    pub const ALL: [SourceKind; 4] = [
        SourceKind::Point,
        SourceKind::Line,
        SourceKind::Arc,
        SourceKind::Circle,
    ];
}

/// How a warning names a pattern source: its kind and where it sits, not
/// its id (mockup row 179e, #2772).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SourceName {
    /// The source is not in the sketch: named by its id.
    Missing(SketchEntityId),
    /// The source and its position in mm.
    At { kind: SourceKind, at: Point },
    /// The source, whose position is unknown.
    Unplaced(SourceKind),
}

/// The numbering expression that failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NumberingField {
    Start,
    Step,
}

/// Why a numbering expression gave no number.
#[derive(Debug, Clone, PartialEq)]
pub struct NumberingFault {
    pub field: NumberingField,
    /// The authored expression.
    pub expr: String,
    /// It did not parse (`true`) or did not evaluate.
    pub parse: bool,
    pub error: ExprError,
}

/// The depopulation slot a mask failed at: a grid cell or an index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MaskSlot {
    Cell(usize, usize),
    Index(usize),
}

/// One thing a footprint sketch bake skipped, ignored or fell back on. A
/// `detail` is the evaluator's own text for a failed expression.
#[derive(Debug, Clone, PartialEq)]
pub enum BakeWarning {
    // Closed profiles (courtyard, mask, paste, pour, keepout, cutout).
    /// The attribute sits on a Circle, which seeds no profile.
    SeedNotAnEdge {
        entity: SketchEntityId,
        attr: ProfileAttr,
    },
    ProfileBranches {
        entity: SketchEntityId,
        attr: ProfileAttr,
    },
    TraceFailed {
        entity: SketchEntityId,
        attr: ProfileAttr,
        error: TraceError,
    },
    /// A profile that does not close: one per gap, at its middle and with
    /// its width when an end pairs, at the end when none does, unplaced
    /// when no end has a position.
    ProfileOpen {
        attr: ProfileAttr,
        gap_mm: Option<f64>,
        at: Option<Point>,
    },
    CourtyardExtra {
        entity: SketchEntityId,
    },
    CourtyardCircle {
        entity: SketchEntityId,
    },
    CutoutRadiusFailed {
        entity: SketchEntityId,
        detail: String,
    },
    /// A pocket whose depth expression gives no usable depth (#2595): the
    /// cutout is skipped, as one with an unevaluable radius is.
    CutoutDepthFailed {
        entity: SketchEntityId,
        detail: String,
    },
    PourClearanceFailed {
        entity: SketchEntityId,
        detail: String,
    },
    PourMinThicknessFailed {
        entity: SketchEntityId,
        detail: String,
    },
    PourCornersUnshapeable {
        entity: SketchEntityId,
    },
    // V-scores.
    VScoreNotALine {
        entity: SketchEntityId,
    },
    VScoreStartMissing {
        entity: SketchEntityId,
    },
    VScoreEndMissing {
        entity: SketchEntityId,
    },
    VScoreDepthFailed {
        entity: SketchEntityId,
        detail: String,
    },
    VScoreMinWebFailed {
        entity: SketchEntityId,
        detail: String,
    },
    // Silk.
    SilkNotASilkLayer {
        entity: SketchEntityId,
        layer: PcbLayer,
    },
    SilkOnAPoint {
        entity: SketchEntityId,
    },
    SilkEndpointMissing {
        entity: SketchEntityId,
        point: SketchEntityId,
    },
    // The 3D body.
    BodyTopPlanes {
        count: usize,
    },
    BodyOffsetNotFinite {
        expr: String,
        value: f64,
        kept: f32,
    },
    BodyOffsetOutOfRange {
        expr: String,
        value: f64,
        kept: f32,
    },
    BodyOffsetFailed {
        expr: String,
        detail: String,
        kept: f32,
    },
    BodyProfileOpen,
    BodyProfileBranches,
    BodyTraceFailed {
        error: TraceError,
    },
    /// More closed profiles on the BodyTop plane than the one that bakes.
    BodyProfileExtra {
        count: usize,
    },
    /// A chain on the BodyTop plane that does not close, ignored by the body
    /// bake. One per kind of `error`.
    BodyChainIgnored {
        error: TraceError,
    },
    // Pads.
    FiducialPasteIgnored {
        pad: String,
    },
    FiducialDrillIgnored {
        pad: String,
    },
    FiducialShapeForced {
        pad: String,
    },
    PasteGridIgnored {
        pad: String,
    },
    PasteCustomIgnored {
        pad: String,
    },
    /// A trapezoid whose delta makes no copper with the pad's size.
    TrapezoidNoCopper {
        pad: String,
        fault: PadShapeFault,
    },
    CustomProfileEmpty {
        pad: String,
    },
    CustomProfileTraceFailed {
        pad: String,
        error: TraceError,
    },
    /// A custom pad whose closed profile is not a simple polygon with area
    /// (it crosses itself): nothing bakes for the pad (mockup row 219).
    CustomProfileRefused {
        pad: String,
        fault: PadShapeFault,
    },
    /// A custom pad whose profile does not close: nothing bakes for the pad.
    /// `pad` is its number and, when set, its name; the open ends come as
    /// `ProfileOpen` warnings (mockup row 219).
    CustomProfileOpen {
        pad: String,
    },
    // Patterns.
    ArrayOverCap {
        label: ArrayLabel,
        source: SketchEntityId,
        instances: usize,
        limit: usize,
    },
    ArrayCountOverflows {
        label: ArrayLabel,
        source: SketchEntityId,
        limit: usize,
    },
    ArrayCountNotANumber {
        label: ArrayLabel,
        source: SketchEntityId,
        field: CountField,
    },
    LinearCountRefused {
        source: SketchEntityId,
        count: i64,
    },
    GridSizeRefused {
        source: SketchEntityId,
        nx: i64,
        ny: i64,
    },
    PolarCountRefused {
        source: SketchEntityId,
        count: i64,
    },
    PolarSweepNotAnAngle {
        source: SketchEntityId,
    },
    PolarCenterUnplaced {
        center: SketchEntityId,
    },
    PolarSourceUnplaced {
        source: SketchEntityId,
    },
    PatternSourceUnplaced {
        source: SketchEntityId,
    },
    /// A plain array whose source entity is not in the sketch.
    ArraySourceMissing {
        label: ArrayLabel,
        source: SketchEntityId,
    },
    /// A footprint pattern repeats a pad or silk only: its source is
    /// neither (#3244).
    SourceNotPadOrSilk {
        pattern: PatternLabel,
        name: SourceName,
    },
    PatternLoops {
        pattern: ArrayId,
    },
    PatternMissing {
        pattern: ArrayId,
    },
    PatternChainBroken {
        pattern: ArrayId,
    },
    MirrorLineMissing {
        mirror: ArrayId,
    },
    DepopulationFailed {
        label: ArrayLabel,
        source: SketchEntityId,
        slot: MaskSlot,
        error: ExprError,
    },
    // Pattern numbering.
    LinearNumberingFailed {
        source: SketchEntityId,
        fault: NumberingFault,
    },
    GridNumberingFailed {
        source: SketchEntityId,
        fault: NumberingFault,
    },
    BgaOnLinear {
        source: SketchEntityId,
    },
    BgaStartRowInvalid {
        source: SketchEntityId,
        start_row: char,
    },
    LinearNamesRanOut {
        source: SketchEntityId,
        index: usize,
    },
    GridNamesRanOut {
        source: SketchEntityId,
        i: usize,
        j: usize,
        index: usize,
    },
}

impl BakeWarning {
    /// Whether this is the open-profile warning of the end at `at`, so a
    /// list that names that end does not say it twice. Places compare as
    /// the warning shows them, to 0.01 mm.
    pub fn names_open_end_at(&self, at: Point) -> bool {
        let hundredths = |p: Point| ((p.x * 100.0).round(), (p.y * 100.0).round());
        matches!(self, BakeWarning::ProfileOpen { at: Some(here), .. } if hundredths(*here) == hundredths(at))
    }
}
