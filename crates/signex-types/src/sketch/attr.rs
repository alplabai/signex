use std::collections::BTreeMap;

use crate::pad_thermal::PadThermal;
use crate::pcb_layer::PcbLayer;
use serde::{Deserialize, Serialize};

use crate::sketch::id::SketchEntityId;

/// Pad mounting style.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum PadKind {
    #[default]
    Smd,
    Tht,
    NptHole,
    ConnectorPad,
    /// Fiducial / vision-alignment marker. Single side, no paste,
    /// no drill. Default mask margin is 1.0 mm when
    /// `mask_margin_expr` is `None`.
    Fiducial,
    /// Castellated half-hole — plated through-hole on the board edge,
    /// halved by the parent PCB outline router. Bakes as Tht in v0.13.
    Castellated,
}

/// Pad copper side. Drives the layer set assembled at bake time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum PadSide {
    #[default]
    Top,
    Bottom,
    /// Both copper sides. Required for THT and NPT pads.
    All,
}

/// Drill specification for THT / NPT pads.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrillSpec {
    /// Drill diameter — expression evaluated to a length (mm).
    pub diameter_expr: String,
    /// `None` = round drill; `Some(expr)` = oval slot whose
    /// long-axis length evaluates from `expr`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_length_expr: Option<String>,
    /// Plated through-hole. `false` = NPT (non-plated mounting hole).
    #[serde(default = "default_true")]
    pub plated: bool,
}

fn default_true() -> bool {
    true
}

/// Pad-level electrical-type flag. Altium's PCB pad Properties shows
/// only three values (`Load / Source / Terminator`) — distinct from
/// the schematic Pin's eight-value enum. Used by Signal-Integrity
/// rules and the testpoint auto-classifier; defaults to `Load`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum ElectricalType {
    #[default]
    Load,
    Source,
    Terminator,
}

impl ElectricalType {
    pub const ALL: &'static [ElectricalType] = &[
        ElectricalType::Load,
        ElectricalType::Source,
        ElectricalType::Terminator,
    ];
    pub fn label(self) -> &'static str {
        match self {
            ElectricalType::Load => "Load",
            ElectricalType::Source => "Source",
            ElectricalType::Terminator => "Terminator",
        }
    }
    pub fn is_default(&self) -> bool {
        matches!(self, ElectricalType::Load)
    }
}

impl std::fmt::Display for ElectricalType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// Mechanical feature applied to a pad on the named side. Altium's
/// Pad Features section exposes this exactly:
///   - `None`        — bare copper / no machining.
///   - `Counterbore` — flat-bottom recess machined around the hole
///     to seat a fastener head flush.
///   - `Countersink` — conical recess machined around the hole for
///     a flat-head fastener.
///
/// The earlier "Solder Bumps / Glue Dots / Adhesive Beads" variants
/// were factually wrong — those are mechanical-layer purposes
/// (Glue Points / Coating / Gold Plating) authored as separate
/// primitives on dedicated mechanical layers, not pad fields.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum PadFeature {
    #[default]
    None,
    Counterbore,
    Countersink,
}

impl PadFeature {
    pub const ALL: &'static [PadFeature] = &[
        PadFeature::None,
        PadFeature::Counterbore,
        PadFeature::Countersink,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PadFeature::None => "None",
            PadFeature::Counterbore => "Counterbore",
            PadFeature::Countersink => "Countersink",
        }
    }

    pub fn is_none(&self) -> bool {
        matches!(self, PadFeature::None)
    }
}

impl std::fmt::Display for PadFeature {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// Test-point participation flags. Each bool selects one of the four
/// test-point columns in Altium's Testpoint sub-section
/// (Top Assembly / Top Fab / Bottom Assembly / Bottom Fab).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestpointFlags {
    #[serde(default)]
    pub top_assembly: bool,
    #[serde(default)]
    pub top_fab: bool,
    #[serde(default)]
    pub bottom_assembly: bool,
    #[serde(default)]
    pub bottom_fab: bool,
}

impl TestpointFlags {
    pub fn is_default(&self) -> bool {
        !self.top_assembly && !self.top_fab && !self.bottom_assembly && !self.bottom_fab
    }
}

/// Per-side mask + paste expansions and the tented flag. Each Option
/// expression overrides the rule-driven default at bake time. `None`
/// here means "use the rule-driven value" — same convention as
/// Altium's "Rule Expansion" cell.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PadStackOverrides {
    /// Override for top-side paste expansion (mm). `None` = rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paste_top_expr: Option<String>,
    /// Override for top-side paste expansion (% of pad). Mutually
    /// exclusive with `paste_top_expr` — UI keeps one populated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paste_top_pct: Option<f64>,
    /// Override for bottom-side paste expansion (mm).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paste_bottom_expr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paste_bottom_pct: Option<f64>,
    /// Per-side paste enable. Default `true`. `false` skips paste
    /// stencil for that side.
    #[serde(default = "default_true")]
    pub paste_top_enabled: bool,
    #[serde(default = "default_true")]
    pub paste_bottom_enabled: bool,
    /// Override for top-side mask expansion (mm). `None` = rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask_top_expr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask_bottom_expr: Option<String>,
    /// Per-side tented flag. `true` skips the mask opening entirely.
    #[serde(default)]
    pub mask_top_tented: bool,
    #[serde(default)]
    pub mask_bottom_tented: bool,
    /// Thermal-relief style on copper — `false` = direct connect.
    #[serde(default = "default_true")]
    pub thermal_relief: bool,
    /// Corner-radius percentage (0..50) for `PadShape::RoundRect`.
    /// Mirrored to / from `PadShape::RoundRect.radius_ratio_expr`
    /// when the shape is round-rect; preserved here for the Altium
    /// "Round Rectangle" UI even when the shape is changed and back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_radius_pct: Option<f64>,
    /// The pad's own thermal relief air gap, spoke width and spokes
    /// (#2593), each `None` following the pour; written only when set.
    #[serde(default, skip_serializing_if = "PadThermal::is_rule")]
    pub thermal: PadThermal,
}

/// Hand-written so the paste-enable and thermal-relief flags default to
/// `true`, matching their serde defaults above.
impl Default for PadStackOverrides {
    fn default() -> Self {
        Self {
            paste_top_expr: None,
            paste_top_pct: None,
            paste_bottom_expr: None,
            paste_bottom_pct: None,
            paste_top_enabled: true,
            paste_bottom_enabled: true,
            mask_top_expr: None,
            mask_bottom_expr: None,
            mask_top_tented: false,
            mask_bottom_tented: false,
            thermal_relief: true,
            corner_radius_pct: None,
            thermal: PadThermal::RULE,
        }
    }
}

impl PadStackOverrides {
    pub fn is_default(&self) -> bool {
        self.paste_top_expr.is_none()
            && self.paste_top_pct.is_none()
            && self.paste_bottom_expr.is_none()
            && self.paste_bottom_pct.is_none()
            && self.paste_top_enabled
            && self.paste_bottom_enabled
            && self.mask_top_expr.is_none()
            && self.mask_bottom_expr.is_none()
            && !self.mask_top_tented
            && !self.mask_bottom_tented
            && self.thermal_relief
            && self.corner_radius_pct.is_none()
            && self.thermal.is_rule()
    }
}

/// Attribute attached to a Real Point on a `BoardTopPlane` to
/// indicate that this point bakes to a footprint pad.
///
/// `Default` exists so existing literal constructors can omit the
/// pad-stack / feature / testpoint fields via `..PadAttr::default()`.
/// The derived default is a blank pad: empty `number`, the default
/// `kind`, `side` and `shape`, empty `size_x_expr` / `size_y_expr`
/// (the caller must fill in the size expressions) and no overrides.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PadAttr {
    pub number: String,
    /// The pad's name beside its number (mockup row 219: "2 GND"), set where
    /// the pad is authored: the sketch. The baked library pad keeps none.
    /// Written only when set, which needs `snxfpt/1.9`
    /// ([`SketchData::has_pad_name`](crate::sketch::data::SketchData::has_pad_name)).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default)]
    pub kind: PadKind,
    #[serde(default)]
    pub side: PadSide,
    pub shape: PadShape,
    pub size_x_expr: String,
    pub size_y_expr: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation_expr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset_x_expr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset_y_expr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drill: Option<DrillSpec>,
    /// Global (both sides) mask expansion fallback. Per-side overrides
    /// live in `stack.mask_top_expr` / `stack.mask_bottom_expr`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask_margin_expr: Option<String>,
    /// Global paste expansion fallback. Per-side overrides live in
    /// `stack.paste_*`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paste_margin_expr: Option<String>,
    #[serde(default)]
    pub paste_apertures: PasteAperturePattern,
    /// Optional pad-template name. Empty = no template. Pad templates
    /// pre-package shape + hole + paste/mask defaults so a footprint
    /// can re-use a stack across many pads.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub template: String,
    /// Optional library-of-record reference for the pad template.
    /// Empty = local / template stored in this footprint.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub library: String,
    /// Per-side pad-stack overrides — paste/mask/tented + thermal +
    /// corner radius.
    #[serde(default, skip_serializing_if = "PadStackOverrides::is_default")]
    pub stack: PadStackOverrides,
    /// Top-side surface feature.
    #[serde(default, skip_serializing_if = "PadFeature::is_none")]
    pub feature_top: PadFeature,
    /// Bottom-side surface feature.
    #[serde(default, skip_serializing_if = "PadFeature::is_none")]
    pub feature_bottom: PadFeature,
    /// Test-point participation.
    #[serde(default, skip_serializing_if = "TestpointFlags::is_default")]
    pub testpoint: TestpointFlags,
    /// Altium-parity electrical-type flag (Load/Source/Terminator).
    #[serde(default, skip_serializing_if = "ElectricalType::is_default")]
    pub electrical_type: ElectricalType,
    /// Net assignment (PCB-level). Empty = unassigned. Persists on
    /// the pad so footprint-level edits don't lose net info on
    /// component sync.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub net: String,
    /// Locked flag — pads with `locked == true` resist accidental
    /// drag / delete / move-by-arrow-keys. The dispatcher MUST
    /// honour this on every mutating gesture.
    #[serde(default, skip_serializing_if = "is_false")]
    pub locked: bool,
    /// Pad Hole tolerance (mm, plus side). Reporting-only — used by
    /// IPC-356 / drill-table export, not by any DRC rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hole_tolerance_plus_mm: Option<f64>,
    /// Pad Hole tolerance (mm, minus side).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hole_tolerance_minus_mm: Option<f64>,
    /// Pad Hole rotation in degrees — orients Slot / Rectangular
    /// holes around the pad centre. Round holes ignore.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hole_rotation_deg: Option<f64>,
    /// Copper offset X (mm) — shifts the copper pad relative to the
    /// hole centre. Used for stress relief or finger-pad designs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copper_offset_x_mm: Option<f64>,
    /// Copper offset Y (mm).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copper_offset_y_mm: Option<f64>,
    /// DURABLE ownership ledger — every sketch entity minted for this
    /// pad (bbox corners, edge anchors, arc centres, the outline Lines
    /// / Arcs / Circle), centre included.
    ///
    /// The editor-side mirror used to answer "which entities does this
    /// pad own?" from three `EditorPad` fields — `sketch_entity_id`,
    /// `corner_entity_ids`, `shape_params` — none of which round-trip
    /// through `Pad`. After a save + reopen the answer was "none", so a
    /// Pads-mode move stranded the pad's outline where it was minted
    /// and a Pads-mode delete left the whole outline (and its `PadAttr`
    /// centre) behind, resurrecting the pad on the next bake.
    ///
    /// It lives on the `PadAttr` because the `PadAttr` is the only pad
    /// fact the sketch itself persists. Empty for pads written before
    /// this field existed: the mirror then falls back to the volatile
    /// fields, which is exactly the old behaviour.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub owned: Vec<SketchEntityId>,
    /// The editor's shape-parameter ledger for this pad, kept so it
    /// survives save + reopen (#3737): the corner Arc sidecars
    /// (`corner_r_ne_arc` = an entity id slug) and the parameter
    /// bindings (`corner_r`, a per-corner `corner_r_ne`, ...). Empty for
    /// pads written before this field existed; the editor then keeps
    /// its session copy, the old behaviour.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub shape_params: BTreeMap<String, String>,
}

fn is_false(v: &bool) -> bool {
    !v
}

/// Pad copper outline.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "PascalCase")]
pub enum PadShape {
    #[default]
    Round,
    Rect,
    /// Rounded rectangle — `radius_ratio_expr` ∈ 0..0.5.
    RoundRect {
        radius_ratio_expr: String,
    },
    Oval,
    /// Rectangle with chamfered corners.
    Chamfered {
        chamfer_ratio_expr: String,
        corners: ChamferedCorners,
    },
    /// Trapezoid (#2242): how much longer the +y edge is than the −y edge
    /// (`delta_x_expr`) or the +x edge than the −x edge (`delta_y_expr`),
    /// as lengths; at most one is non-zero.
    Trapezoid {
        delta_x_expr: String,
        delta_y_expr: String,
    },
    /// Arbitrary polygon outline.
    Custom(CustomPadShape),
}

/// Which corners of a Chamfered pad are beveled.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChamferedCorners {
    #[serde(default)]
    pub top_left: bool,
    #[serde(default)]
    pub top_right: bool,
    #[serde(default)]
    pub bottom_right: bool,
    #[serde(default)]
    pub bottom_left: bool,
}

impl ChamferedCorners {
    pub const ALL: Self = Self {
        top_left: true,
        top_right: true,
        bottom_right: true,
        bottom_left: true,
    };
}

/// Source of a `PadShape::Custom` polygon.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "PascalCase")]
pub enum CustomPadShape {
    /// Static polygon — points relative to pad center, in mm.
    StaticPoints { points: Vec<[f64; 2]> },
    /// Sketch-driven polygon — closed-loop set of sketch entities.
    /// v0.13 round-trips; bake falls back to bbox-rect with warning.
    SketchProfile { source: Vec<SketchEntityId> },
}

/// Solder-paste aperture layout for a pad.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "PascalCase")]
#[derive(Default)]
pub enum PasteAperturePattern {
    #[default]
    Single,
    Grid {
        nx_expr: String,
        ny_expr: String,
        coverage_expr: String,
    },
    Custom {
        source: Vec<SketchEntityId>,
    },
}

/// Closed sketch profile bakes as a silkscreen line/arc set.
/// v0.13 round-trips; v0.14 bakes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SilkAttr {
    #[serde(with = "crate::sketch::layer_serde")]
    pub layer: PcbLayer,
}

/// Closed sketch profile bakes as the courtyard polygon.
/// v0.13 round-trips; v0.14 bakes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CourtyardAttr {}

/// Closed sketch profile bakes as a mask opening (cutout).
/// v0.13 round-trips; v0.14 bakes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MaskOpeningAttr {
    #[serde(with = "crate::sketch::layer_serde")]
    pub layer: PcbLayer,
}

/// Closed sketch profile bakes as an explicit mask cover.
/// v0.13 round-trips; v0.14 bakes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MaskExcludeAttr {
    #[serde(with = "crate::sketch::layer_serde")]
    pub layer: PcbLayer,
}

/// Closed sketch profile bakes as a stencil paste aperture.
/// v0.13 round-trips; v0.14 bakes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PasteApertureAttr {
    #[serde(with = "crate::sketch::layer_serde")]
    pub layer: PcbLayer,
}

/// Closed sketch profile bakes as a copper-fill region.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PourAttr {
    #[serde(with = "crate::sketch::layer_serde")]
    pub layer: PcbLayer,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net: Option<String>,
    #[serde(default)]
    pub fill_type: PourFillType,
    #[serde(default)]
    pub thermal_relief: ThermalRelief,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clearance_expr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_thickness_expr: Option<String>,
    #[serde(default)]
    pub priority: u32,
    /// How the bake shapes the convex corners of the outline: the board
    /// pour's model (#2578, `Zone::corners`), used as is (#2598). Not
    /// written when Sharp.
    #[serde(
        default,
        skip_serializing_if = "crate::zone_pour_shape::PourCorners::is_sharp"
    )]
    pub corners: crate::zone_pour_shape::PourCorners,
    /// The radius of a Rounded corner or the cut of a Chamfer, in mm, as
    /// `Zone::corner_size`. Not written when 0.
    #[serde(default, skip_serializing_if = "is_zero_mm")]
    pub corner_size: f64,
}

impl PourAttr {
    /// Whether the pour stores corners other than Sharp: what a footprint
    /// file needs `snxfpt/1.5` for (`FootprintFile::needs_1_5`, #2598). A
    /// size alone, with Sharp corners, shapes nothing and raises nothing.
    pub fn has_corner_shape(&self) -> bool {
        !self.corners.is_sharp()
    }

    /// The corner shape and size, in mm, the bake gives the outline; `None`
    /// for Sharp corners or a size that is not a positive number, which
    /// bake the outline as drawn, as on the board (`Zone::pour_corner_shape`).
    pub fn corner_shape(&self) -> Option<(crate::zone_pour_shape::PourCorners, f64)> {
        let size = self.corner_size;
        (self.has_corner_shape() && size.is_finite() && size > 0.0).then_some((self.corners, size))
    }
}

/// Whether a stored length is 0, so its key is left out.
fn is_zero_mm(value: &f64) -> bool {
    *value == 0.0
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum PourFillType {
    #[default]
    Solid,
    Hatched,
    Outline,
}

impl PourFillType {
    /// Display order used by Properties-panel pick_lists. Mirrors the
    /// declaration order on the enum.
    pub const ALL: &'static [PourFillType] = &[
        PourFillType::Solid,
        PourFillType::Hatched,
        PourFillType::Outline,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PourFillType::Solid => "Solid",
            PourFillType::Hatched => "Hatched",
            PourFillType::Outline => "Outline",
        }
    }
}

impl std::fmt::Display for PourFillType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// Thermal relief — how the pour connects to same-net pads.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThermalRelief {
    #[serde(default = "default_thermal_enabled")]
    pub enabled: bool,
    #[serde(default = "default_thermal_gap")]
    pub gap_expr: String,
    #[serde(default = "default_thermal_spoke")]
    pub spoke_width_expr: String,
    #[serde(default = "default_thermal_spoke_count")]
    pub spoke_count: u8,
}

impl Default for ThermalRelief {
    fn default() -> Self {
        Self {
            enabled: true,
            gap_expr: "0.508mm".into(),
            spoke_width_expr: "0.254mm".into(),
            spoke_count: 4,
        }
    }
}

fn default_thermal_enabled() -> bool {
    true
}
fn default_thermal_gap() -> String {
    "0.508mm".into()
}
fn default_thermal_spoke() -> String {
    "0.254mm".into()
}
fn default_thermal_spoke_count() -> u8 {
    4
}

/// Closed sketch profile bakes as a keepout region.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeepoutAttr {
    #[serde(with = "crate::sketch::layer_serde")]
    pub layer: PcbLayer,
    pub kinds: KeepoutKinds,
}

/// Keepout category bitfield.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeepoutKinds {
    #[serde(default)]
    pub no_routing: bool,
    #[serde(default)]
    pub no_components: bool,
    #[serde(default)]
    pub no_copper: bool,
    #[serde(default)]
    pub no_vias: bool,
    #[serde(default)]
    pub no_drilling: bool,
    #[serde(default)]
    pub no_pours: bool,
    /// Surface (undrilled) pads (#4355). Off unless set, and not written
    /// when off, so a keepout saved before it reads the same.
    #[serde(default, skip_serializing_if = "crate::zone_pour::is_off")]
    pub no_smd_pads: bool,
    /// Drilled (through-hole) pads, their copper on every layer the keepout
    /// covers (#4355). Off unless set, and not written when off.
    #[serde(default, skip_serializing_if = "crate::zone_pour::is_off")]
    pub no_th_pads: bool,
}

impl KeepoutKinds {
    /// "No copper of any kind" — common preset.
    pub const ALL_COPPER: Self = Self {
        no_routing: true,
        no_components: false,
        no_copper: true,
        no_vias: true,
        no_drilling: false,
        no_pours: true,
        no_smd_pads: false,
        no_th_pads: false,
    };

    /// Antenna keep-clear — alias for ALL_COPPER.
    pub const ANTENNA: Self = Self::ALL_COPPER;

    /// "No traces under this part" — typical for crystals, magnetics.
    pub const NO_ROUTING: Self = Self {
        no_routing: true,
        no_components: false,
        no_copper: false,
        no_vias: true,
        no_drilling: false,
        no_pours: false,
        no_smd_pads: false,
        no_th_pads: false,
    };

    /// Whether no kind is forbidden: a keepout that keeps nothing out,
    /// which a command or Properties refuses (#4355).
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Whether a pad's copper is forbidden here: `no_copper` forbids every
    /// pad, `no_smd_pads` an undrilled one, `no_th_pads` a drilled one
    /// (#4355). The drilled part alone under `no_drilling` is judged apart.
    pub fn forbids_pad(&self, drilled: bool) -> bool {
        self.no_copper
            || if drilled {
                self.no_th_pads
            } else {
                self.no_smd_pads
            }
    }

    /// Whether a via is forbidden here: under `no_vias`, `no_drilling` or
    /// `no_copper`. The one rule the design rule check, the router and the
    /// stitching, teardrop and gloss obstacles share (#4355).
    pub fn forbids_via(&self) -> bool {
        self.no_vias || self.no_drilling || self.no_copper
    }

    /// Whether a track or arc is forbidden here: under `no_routing` or
    /// `no_copper`.
    pub fn forbids_track(&self) -> bool {
        self.no_routing || self.no_copper
    }

    /// Whether a polygon pour is kept out of this keepout's area: under
    /// `no_pours` or `no_copper`.
    pub fn forbids_pour(&self) -> bool {
        self.no_pours || self.no_copper
    }
}

/// Closed sketch profile on a `BoardTopPlane` bakes as a board cutout.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoardCutoutAttr {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge_radius_expr: Option<String>,
    #[serde(default = "default_through")]
    pub through: bool,
    /// Pocket depth (#2595): how far the cut goes in from [`Self::side`],
    /// in mm once evaluated. Read only while `through` is false; `None`
    /// is a pocket with no depth given yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth_expr: Option<String>,
    /// The side a pocket is cut from (#2595). Written only when Bottom.
    #[serde(default, skip_serializing_if = "PocketSide::is_top")]
    pub side: PocketSide,
}

impl Default for BoardCutoutAttr {
    /// A sharp-cornered cutout through the board.
    fn default() -> Self {
        Self {
            edge_radius_expr: None,
            through: true,
            depth_expr: None,
            side: PocketSide::Top,
        }
    }
}

impl BoardCutoutAttr {
    /// Whether the attribute holds pocket data an older build would drop:
    /// a pocket (not through the board) with a depth or a bottom side
    /// (#2595). A through cutout's leftover depth or side is no pocket: no
    /// output reads it (#3320).
    pub fn has_pocket_data(&self) -> bool {
        !self.through && (self.depth_expr.is_some() || !self.side.is_top())
    }

    /// The attribute as a save writes it: a through cutout's leftover side
    /// is cleared, so it neither reaches the file nor raises its token
    /// (Caner, 2026-11-30, #3320).
    pub fn as_saved(&self) -> Self {
        let mut saved = self.clone();
        if saved.through {
            saved.side = PocketSide::Top;
        }
        saved
    }
}

fn default_through() -> bool {
    true
}

/// The board side a depth-limited cutout (pocket) is cut from (#2595).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum PocketSide {
    #[default]
    Top,
    Bottom,
}

impl PocketSide {
    /// `skip_serializing_if` helper: the default side is not written.
    pub fn is_top(&self) -> bool {
        matches!(self, Self::Top)
    }
}

/// Why a pocket depth cannot be used (#2595): the boundary check every
/// writer of a depth runs.
#[derive(Clone, Copy, Debug, PartialEq, thiserror::Error)]
pub enum PocketDepthError {
    #[error("the pocket depth is not a finite number")]
    NotFinite,
    #[error("the pocket depth must be greater than zero")]
    NotPositive,
    #[error("the pocket depth {depth} mm is not less than the board thickness {thickness} mm")]
    NotLessThanThickness { depth: f64, thickness: f64 },
    /// The board's thickness is not finite and above zero, so no depth is
    /// inside it (#3320).
    #[error("the board thickness {thickness} mm is not above zero, so no pocket depth fits in it")]
    NoBoardThickness { thickness: f64 },
}

/// Check the thickness in mm of the board a pocket is cut into (`None`: no
/// board, as in a footprint): finite and above zero (#3320).
pub fn check_pocket_board(thickness: Option<f64>) -> Result<(), PocketDepthError> {
    match thickness {
        Some(thickness) if !(thickness.is_finite() && thickness > 0.0) => {
            Err(PocketDepthError::NoBoardThickness { thickness })
        }
        _ => Ok(()),
    }
}

/// Check a pocket depth in mm: finite, above zero and, when the board
/// thickness is known, below it. A known thickness that is not finite and
/// above zero refuses every depth ([`check_pocket_board`]).
pub fn check_pocket_depth(depth: f64, thickness: Option<f64>) -> Result<f64, PocketDepthError> {
    if !depth.is_finite() {
        return Err(PocketDepthError::NotFinite);
    }
    if depth <= 0.0 {
        return Err(PocketDepthError::NotPositive);
    }
    check_pocket_board(thickness)?;
    if let Some(thickness) = thickness
        && depth >= thickness
    {
        return Err(PocketDepthError::NotLessThanThickness { depth, thickness });
    }
    Ok(depth)
}

/// Circle entity attribute on a board sketch: this circle is a mounting
/// hole (#2234). The circle's centre places the hole; its diameter is the
/// drill unless `drill_expr` overrides it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MountingHoleAttr {
    /// Drill diameter as an expression (`"3.2mm"`, `"= hole_d"`). `None`:
    /// the circle's own diameter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drill_expr: Option<String>,
    /// Whether the hole is plated.
    #[serde(default)]
    pub plated: bool,
    /// Name of the board net a plated hole joins (for example `GND`).
    /// `None`: an isolated or unplated hole. The bake turns the name into
    /// the board's net number, so a renumbered net table keeps the link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net: Option<String>,
}

/// Line entity attribute: this line is a V-score path.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VScoreHintAttr {
    #[serde(default = "default_v_depth")]
    pub depth_fraction_expr: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_web_expr: Option<String>,
    #[serde(default)]
    pub side: VScoreSide,
}

fn default_v_depth() -> String {
    "0.333".into()
}

/// The serde defaults: a third of the board each side, no minimum web.
impl Default for VScoreHintAttr {
    fn default() -> Self {
        Self {
            depth_fraction_expr: default_v_depth(),
            min_web_expr: None,
            side: VScoreSide::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum VScoreSide {
    #[default]
    Both,
    Top,
    Bottom,
}

#[cfg(test)]
mod pad_stack_default_tests {
    use super::*;

    #[test]
    fn default_matches_serde_defaults() {
        let from_serde: PadStackOverrides = serde_json::from_str("{}").unwrap();
        assert_eq!(PadStackOverrides::default(), from_serde);
        assert!(from_serde.is_default());
        assert!(PadStackOverrides::default().paste_top_enabled);
        assert!(PadStackOverrides::default().thermal_relief);
    }
}

#[cfg(test)]
mod pocket_tests {
    use super::*;

    /// #3320: a board whose thickness is not finite and above zero takes
    /// no depth, with its own reason; with no board, any finite depth above
    /// zero is taken.
    #[test]
    fn a_board_with_no_thickness_refuses_every_depth() {
        for thickness in [0.0, -1.6, f64::NAN, f64::INFINITY] {
            let refused = check_pocket_depth(0.6, Some(thickness)).expect_err("refused");
            assert!(
                matches!(refused, PocketDepthError::NoBoardThickness { .. }),
                "{thickness}: {refused:?}"
            );
        }
        assert_eq!(check_pocket_depth(0.6, None), Ok(0.6));
        assert_eq!(check_pocket_depth(0.6, Some(1.6)), Ok(0.6));
        assert_eq!(
            check_pocket_depth(f64::INFINITY, Some(0.0)),
            Err(PocketDepthError::NotFinite),
            "the depth's own fault comes first"
        );
    }

    /// #3320: a through cutout's leftover depth or bottom side is no pocket
    /// data, and a save clears the side (Caner, 2026-11-30).
    #[test]
    fn a_through_cutout_with_a_stale_side_holds_no_pocket_data() {
        let stale = BoardCutoutAttr {
            through: true,
            depth_expr: Some("0.6mm".into()),
            side: PocketSide::Bottom,
            ..BoardCutoutAttr::default()
        };
        assert!(!stale.has_pocket_data());
        let saved = stale.as_saved();
        assert_eq!(saved.side, PocketSide::Top);
        assert_eq!(saved.depth_expr, stale.depth_expr, "only the side goes");
        let pocket = BoardCutoutAttr {
            through: false,
            ..stale
        };
        assert!(pocket.has_pocket_data());
        assert_eq!(pocket.as_saved(), pocket, "a pocket keeps its side");
    }
}

#[cfg(test)]
mod pad_name_tests {
    use super::*;

    /// Mockup row 219: a pad without a name writes no `name` key, so an
    /// older file keeps its bytes; one with a name round-trips it.
    #[test]
    fn a_pad_name_is_written_only_when_set_and_round_trips() {
        let plain = PadAttr {
            number: "1".into(),
            ..PadAttr::default()
        };
        let text = serde_json::to_string(&plain).unwrap();
        assert!(!text.contains("\"name\""), "{text}");
        let back: PadAttr = serde_json::from_str(&text).unwrap();
        assert_eq!(back.name, "");

        let named = PadAttr {
            name: "GND".into(),
            ..plain
        };
        let text = serde_json::to_string(&named).unwrap();
        assert!(text.contains("\"name\":\"GND\""), "{text}");
        let back: PadAttr = serde_json::from_str(&text).unwrap();
        assert_eq!(back.name, "GND");
    }
}
