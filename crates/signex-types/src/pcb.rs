use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::format::{BoardUnknown, UnknownColumns, UnknownFields, parse_pcb_layer};
use crate::pad_thermal::PadThermal;
use crate::part::FootprintSourceRef;
use crate::pcb_layer::{CopperLayer, PcbLayer};
use crate::pcb_pad_mask::PadMask;
pub use crate::pcb_stack::{LayerSize, LayerSizes, LayerStack};
use crate::property::PcbProperty;
use crate::schematic::InstancePath;

pub use crate::pcb_component::{ComponentAttributes, ComponentType};
pub use crate::pcb_route_attrs::{MaskExpansion, TrackAttributes, ViaAttributes, ViaMaskSide};
pub use crate::schematic::Point;
pub use room::{Room, RoomBounds, RoomLayer, RoomOutline, RoomShape, RoomSource};

mod footprint_cutouts;
mod footprint_keepouts;
pub mod room;

// ---------------------------------------------------------------------------
// PCB domain constants
// ---------------------------------------------------------------------------

/// Standard PCB board thickness in mm (1.6 mm = 63 mil).
pub const PCB_DEFAULT_THICKNESS_MM: f64 = 1.6;

/// Default PCB grid size in mm (1.27 mm = 50 mil).
pub const PCB_GRID_MM: f64 = 1.27;

/// Default trace / segment width in mm (0.25 mm = ~10 mil).
pub const PCB_DEFAULT_TRACE_WIDTH_MM: f64 = 0.25;

/// Minimum trace width fallback in mm (0.1 mm = ~4 mil).
pub const PCB_TRACK_MIN_MM: f64 = 0.1;

/// Default via finished-hole diameter in mm (0.6 mm = ~24 mil).
pub const PCB_DEFAULT_VIA_DIAMETER_MM: f64 = 0.6;

/// Default via drill diameter in mm (0.3 mm = ~12 mil).
pub const PCB_DEFAULT_VIA_DRILL_MM: f64 = 0.3;

/// Minimum via diameter fallback in mm (0.4 mm = ~16 mil).
pub const PCB_VIA_MIN_DIAMETER_MM: f64 = 0.4;

/// Minimum via drill fallback in mm (0.2 mm = ~8 mil).
pub const PCB_VIA_MIN_DRILL_MM: f64 = 0.2;

/// Default design-rule clearance in mm (0.2 mm = ~8 mil).
pub const PCB_DEFAULT_CLEARANCE_MM: f64 = 0.2;

/// Default copper-zone minimum fill thickness in mm (0.254 mm = 10 mil).
pub const PCB_ZONE_MIN_THICKNESS_MM: f64 = 0.254;

/// Default copper-zone thermal relief gap in mm (0.508 mm = 20 mil).
pub const PCB_THERMAL_GAP_MM: f64 = 0.508;

/// Default copper-zone thermal bridge width in mm (0.254 mm = 10 mil).
pub const PCB_THERMAL_BRIDGE_MM: f64 = 0.254;

/// Default graphic / silkscreen line width in mm (0.1 mm = ~4 mil).
pub const PCB_DEFAULT_GRAPHIC_WIDTH_MM: f64 = 0.1;

/// Default pad size (width and height) in mm (1.0 mm = ~39 mil).
pub const PCB_DEFAULT_PAD_SIZE_MM: f64 = 1.0;

/// Default PCB text / fp_text font size in mm (1.0 mm = ~39 mil).
pub const PCB_DEFAULT_TEXT_SIZE_MM: f64 = 1.0;

/// Stroke thickness for PCB text in mm (0.15 mm = ~6 mil).
pub const PCB_TEXT_THICKNESS_MM: f64 = 0.15;

/// Vertical offset for auto-placed Reference / Value fp_text in mm (2.0 mm = ~79 mil).
pub const PCB_FP_TEXT_OFFSET_MM: f64 = 2.0;

// ---------------------------------------------------------------------------
// Pad / Via enums
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PadType {
    Thru,
    Smd,
    Connect,
    NpThru,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PadShape {
    Circle,
    Rect,
    Oval,
    RoundRect,
    /// A rectangle with one pair of opposite edges of different lengths,
    /// set by [`Pad::trapezoid_delta`] (#2242).
    Trapezoid,
    /// A polygon of the pad's own, [`Pad::custom_outline`] (#2242).
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViaType {
    Through,
    Blind,
    Micro,
}

// ---------------------------------------------------------------------------
// Layer definition
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerDef {
    pub id: u8,
    pub name: String,
    pub layer_type: String,
    /// User-editable name shown for a mechanical layer; empty when unset.
    /// Saved in the optional `[stackup.display_names]` table, keyed by layer name.
    #[serde(default)]
    pub display_name: String,
}

impl LayerDef {
    /// The name to show: the display name when set, else the layer name.
    pub fn display_label(&self) -> &str {
        if self.display_name.is_empty() {
            &self.name
        } else {
            &self.display_name
        }
    }
}

// ---------------------------------------------------------------------------
// PCB setup
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PcbSetup {
    #[serde(default)]
    pub grid_size: f64,
    #[serde(default)]
    pub trace_width: f64,
    #[serde(default)]
    pub via_diameter: f64,
    #[serde(default)]
    pub via_drill: f64,
    #[serde(default)]
    pub clearance: f64,
    #[serde(default)]
    pub track_min_width: f64,
    #[serde(default)]
    pub via_min_diameter: f64,
    #[serde(default)]
    pub via_min_drill: f64,
    /// How far a pour keeps from other copper, in mm, when the pour sets
    /// none of its own (the Rules tab's "Pour – Any"). `None` follows
    /// `clearance`. Written only while set (`snxpcb/1.19`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pour_clearance: Option<f64>,
}

impl PcbSetup {
    /// Whether the board sets its own pour clearance, which a build older
    /// than `snxpcb/1.19` would drop on save.
    pub fn has_pour_clearance(&self) -> bool {
        self.pour_clearance.is_some()
    }
}

// ---------------------------------------------------------------------------
// Net definition
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NetDef {
    pub number: u32,
    pub name: String,
}

// ---------------------------------------------------------------------------
// Drill definition
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DrillDef {
    pub diameter: f64,
    #[serde(default)]
    pub shape: String,
    /// The exact slot of a slotted drill (#3128); `None` for a round drill
    /// or an older `oval` drill whose slot follows the pad.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<crate::pcb_drill_slot::DrillSlot>,
}

// ---------------------------------------------------------------------------
// Pad net reference
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PadNet {
    pub number: u32,
    pub name: String,
}

// ---------------------------------------------------------------------------
// Pad
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pad {
    pub uuid: Uuid,
    #[serde(default)]
    pub number: String,
    pub pad_type: PadType,
    pub shape: PadShape,
    pub position: Point,
    pub size: Point,
    pub drill: Option<DrillDef>,
    #[serde(default)]
    pub layers: Vec<String>,
    pub net: Option<PadNet>,
    /// RoundRect corner radius as a fraction of the shorter side, in
    /// `0.0..=0.5`; read only for [`PadShape::RoundRect`].
    #[serde(default)]
    pub roundrect_ratio: f64,
    /// The pad's own turn in degrees, counter-clockwise in the footprint's
    /// frame, composed with the footprint's rotation. Saved in the optional
    /// `rotation` pad column (`snxpcb/1.3`).
    #[serde(default)]
    pub rotation: f64,
    /// How much longer, in mm, the pad's +y edge is than its −y edge
    /// (`x`), or its +x edge than its −x edge (`y`); at most one is
    /// non-zero. Read only for [`PadShape::Trapezoid`]; see
    /// [`crate::pcb_pad_shape`]. Saved in the optional `trapezoid_delta`
    /// pad column (`snxpcb/1.4`).
    #[serde(default)]
    pub trapezoid_delta: Point,
    /// The copper outline in the pad's own frame, mm, about
    /// [`Self::position`]: a simple polygon that turns with the pad. Read
    /// only for [`PadShape::Custom`]. Saved in the optional
    /// `custom_outline` pad column (`snxpcb/1.4`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub custom_outline: Vec<Point>,
    /// The net was set by hand and the schematic never changes it.
    /// Saved in the optional `net_locked` pad column.
    #[serde(default)]
    pub net_locked: bool,
    /// Copper sizes that differ by layer (#2401); `None` is [`Self::size`]
    /// on every layer. Saved in the optional `layer_sizes` pad column.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_sizes: Option<LayerSizes<Point>>,
    /// Copper layers whose ring Remove Unused Pad Shapes took off (#3499),
    /// as layer tokens; the hole stays. See [`crate::pcb_pad_rings`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removed_rings: Vec<String>,
    /// The pad's own thermal relief values (#2593), each `None` following
    /// the pour. Saved in the optional `thermal` pad column.
    #[serde(default, skip_serializing_if = "PadThermal::is_rule")]
    pub thermal: PadThermal,
    /// The pad's own solder mask and paste expansion (#3228), each `None`
    /// following the board's rule. Saved in the optional `mask_expansion`
    /// pad column (`snxpcb/1.17`).
    #[serde(default, skip_serializing_if = "PadMask::is_rule")]
    pub mask: PadMask,
    /// Keys in this pad's `[extras.pads.<uuid>]` table that this build
    /// does not recognise, kept so a save re-emits them.
    #[serde(default, skip_serializing_if = "UnknownFields::is_empty")]
    pub unknown: UnknownFields,
    /// TSV columns this build does not recognise, kept per row so a
    /// save re-emits them (see [`UnknownColumns`]).
    #[serde(default, skip_serializing_if = "UnknownColumns::is_empty")]
    pub unknown_columns: UnknownColumns,
}

// ---------------------------------------------------------------------------
// Footprint graphic
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FpGraphic {
    #[serde(default)]
    pub graphic_type: String,
    #[serde(default)]
    pub layer: String,
    #[serde(default)]
    pub width: f64,
    pub start: Option<Point>,
    pub end: Option<Point>,
    pub center: Option<Point>,
    pub mid: Option<Point>,
    #[serde(default)]
    pub radius: f64,
    #[serde(default)]
    pub points: Vec<Point>,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub font_size: f64,
    pub position: Option<Point>,
    #[serde(default)]
    pub rotation: f64,
    #[serde(default)]
    pub fill: String,
    /// A text drawing's face, inversion and own mirror (#4582), as keys in
    /// the drawing's own table, each written only when set
    /// (`snxpcb/1.34`). Other drawings set none.
    #[serde(flatten)]
    pub text_style: crate::pcb_text_face::FreeTextStyle,
}

// ---------------------------------------------------------------------------
// Footprint
// ---------------------------------------------------------------------------

/// The placed schematic part a footprint belongs to: the sheet occurrence it
/// sits on plus the UUIDs of every unit of the part (a multi-unit part is
/// several symbol instances that share a designator). Unlike a designator,
/// neither changes when the schematic is re-annotated. Saved in the optional
/// `sch_link` footprint column. See ADR-0005 section 11.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SymbolLink {
    pub sheet: InstancePath,
    /// Unit symbol UUIDs, sorted and without repeats; build with [`Self::new`].
    pub units: Vec<Uuid>,
}

impl SymbolLink {
    /// A link to the part made of `units` on `sheet`.
    pub fn new(sheet: InstancePath, units: impl IntoIterator<Item = Uuid>) -> Self {
        let mut units: Vec<Uuid> = units.into_iter().collect();
        units.sort_unstable();
        units.dedup();
        Self { sheet, units }
    }

    /// Whether this link names the part made of `units` on `sheet`: the same
    /// sheet path and at least one shared unit. The one place that rule lives.
    pub fn names_part(&self, sheet: &InstancePath, units: &[Uuid]) -> bool {
        self.sheet == *sheet && self.units.iter().any(|u| units.contains(u))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Footprint {
    pub uuid: Uuid,
    #[serde(default)]
    pub reference: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub footprint_id: String,
    pub position: Point,
    #[serde(default)]
    pub rotation: f64,
    #[serde(default)]
    pub layer: String,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub pads: Vec<Pad>,
    #[serde(default)]
    pub graphics: Vec<FpGraphic>,
    /// The part's own cutouts and pockets (#3201), in the footprint's frame
    /// like its pads, so they move, turn and flip with it and an update from
    /// the library replaces them. A pocket's `side` is the board face it is
    /// cut from; a flip swaps it as it swaps the pad layers. The board form
    /// is [`Footprint::placed_cutouts`]. A board with any writes
    /// `snxpcb/1.16`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cutouts: Vec<crate::pcb_sketch::PcbCutout>,
    /// The part's own keepouts (#4355), their outlines in the footprint's
    /// frame like its pads and their layers as the board reads them, so
    /// they move and turn with it and a flip swaps their layers as it swaps
    /// the pad layers. The board form is [`Footprint::placed_keepouts`]. A
    /// board with any writes the keepout token (`snxpcb/1.28`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keepouts: Vec<crate::pcb_sketch::PcbKeepout>,
    #[serde(default)]
    pub properties: Vec<PcbProperty>,
    /// The schematic symbol this footprint is the board side of; `None` for
    /// a footprint placed by hand or on a board saved before the link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schematic_link: Option<SymbolLink>,
    /// The library footprint this one was built from; `None` for a footprint
    /// drawn on the board or saved before the field. Saved in the optional
    /// `lib_ref` footprint column. See ADR-0005 section 13.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library_ref: Option<FootprintSourceRef>,
    /// Type, height, locks and the other component settings (#2365). Boxed
    /// so a footprint stays small beside the other board items.
    #[serde(default, skip_serializing_if = "ComponentAttributes::is_default")]
    pub component: Box<ComponentAttributes>,
    /// Keys in this footprint's `[extras.footprints.<uuid>]` table that
    /// this build does not recognise, kept so a save re-emits them.
    #[serde(default, skip_serializing_if = "UnknownFields::is_empty")]
    pub unknown: UnknownFields,
    /// TSV columns this build does not recognise, kept per row so a
    /// save re-emits them (see [`UnknownColumns`]).
    #[serde(default, skip_serializing_if = "UnknownColumns::is_empty")]
    pub unknown_columns: UnknownColumns,
}

// ---------------------------------------------------------------------------
// Traces / routing
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Segment {
    pub uuid: Uuid,
    pub start: Point,
    pub end: Point,
    #[serde(default)]
    pub width: f64,
    #[serde(default)]
    pub layer: String,
    #[serde(default)]
    pub net: u32,
    /// Move, delete and edits other than the lock itself are refused
    /// (#2407). Saved in the optional `locked` track column.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    /// Mask settings (#2378); the lock is `locked`.
    #[serde(default, skip_serializing_if = "TrackAttributes::is_default")]
    pub attributes: TrackAttributes,
    /// TSV columns this build does not recognise, kept per row so a
    /// save re-emits them (see [`UnknownColumns`]).
    #[serde(default, skip_serializing_if = "UnknownColumns::is_empty")]
    pub unknown_columns: UnknownColumns,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Via {
    pub uuid: Uuid,
    pub position: Point,
    #[serde(default)]
    pub diameter: f64,
    #[serde(default)]
    pub drill: f64,
    #[serde(default)]
    pub layers: Vec<String>,
    #[serde(default)]
    pub net: u32,
    #[serde(default = "default_via_type")]
    pub via_type: ViaType,
    /// Move, delete and edits other than the lock itself are refused
    /// (#2407). Saved in the optional `locked` via column.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    /// Diameters that differ by layer (#2401); `None` is [`Self::diameter`]
    /// on every layer. Saved in the optional `layer_sizes` via column.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_sizes: Option<LayerSizes<f64>>,
    /// Copper layers whose ring Remove Unused Pad Shapes took off (#3499),
    /// as layer tokens; the barrel stays. See [`crate::pcb_pad_rings`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removed_rings: Vec<String>,
    /// Mask and tenting settings (#2378); the lock is `locked`.
    #[serde(default, skip_serializing_if = "ViaAttributes::is_default")]
    pub attributes: ViaAttributes,
    /// TSV columns this build does not recognise, kept per row so a
    /// save re-emits them (see [`UnknownColumns`]).
    #[serde(default, skip_serializing_if = "UnknownColumns::is_empty")]
    pub unknown_columns: UnknownColumns,
}

fn default_via_type() -> ViaType {
    ViaType::Through
}

impl Via {
    /// The copper diameter on `layer`: its per-layer size there, else
    /// [`Self::diameter`].
    pub fn diameter_on(&self, layer: CopperLayer) -> f64 {
        self.layer_sizes
            .as_ref()
            .and_then(|sizes| sizes.on(layer))
            .unwrap_or(self.diameter)
    }

    /// The smallest copper diameter on the layers the via passes through:
    /// those of `copper` (the board's copper, top to bottom) between its two
    /// span ends, every one of them when a span end is not copper.
    /// [`Self::diameter`] counts only on a layer its sizes do not cover, as
    /// top/middle/bottom sizes cover every layer.
    pub fn min_diameter(&self, copper: &[CopperLayer]) -> f64 {
        let ends: Option<Vec<CopperLayer>> = self
            .layers
            .iter()
            .map(|name| parse_pcb_layer(name).and_then(PcbLayer::copper))
            .collect();
        let span = ends
            .filter(|ends| !ends.is_empty())
            .and_then(|ends| Some((*ends.iter().min()?, *ends.iter().max()?)));
        copper
            .iter()
            .filter(|&&layer| span.is_none_or(|(from, to)| (from..=to).contains(&layer)))
            .map(|&layer| self.diameter_on(layer))
            .reduce(f64::min)
            .unwrap_or(self.diameter)
    }
}

impl Pad {
    /// The copper size on `layer`: its per-layer size there, else
    /// [`Self::size`].
    pub fn size_on(&self, layer: CopperLayer) -> Point {
        self.layer_sizes
            .as_ref()
            .and_then(|sizes| sizes.on(layer))
            .unwrap_or(self.size)
    }

    /// The pad with its copper size on `layer` (#2401) as its size: the
    /// shape it has on that face, for a reader that draws one face from
    /// [`Self::size`] (the 3D view, the design rule check, #4308).
    pub fn sized_on(&self, layer: CopperLayer) -> Pad {
        Pad {
            size: self.size_on(layer),
            ..self.clone()
        }
    }

    /// The number of the pad's net; 0, no net, when it has none.
    pub fn net_number(&self) -> u32 {
        self.net.as_ref().map_or(0, |net| net.number)
    }
}

// ---------------------------------------------------------------------------
// Zone
// ---------------------------------------------------------------------------

/// The `fill_type` of solid copper drawn as a Fill or a Solid Region (#2373).
pub const SOLID_FILL: &str = "solid";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    pub uuid: Uuid,
    #[serde(default)]
    pub net: u32,
    #[serde(default)]
    pub net_name: String,
    #[serde(default)]
    pub layer: String,
    #[serde(default)]
    pub outline: Vec<Point>,
    /// Cut-outs inside `outline` (keep-out islands): each entry is a closed
    /// polygon the zone does not fill (#818). Not written when empty, so a
    /// zone without holes keeps its exact pre-#818 bytes. A hole with fewer
    /// than 3 vertices is malformed and consumers must skip it, as the
    /// renderer skips an outline with `len() < 3`; the parser does not
    /// validate this.
    ///
    /// Holes must be simple rings, disjoint from each other and strictly
    /// inside `outline`, touching neither it nor each other: the GPU
    /// triangulation and the CPU even-odd fill only agree for such holes. A
    /// cut-out that reaches the outline is a notch, and belongs in `outline`
    /// itself. Both render paths draw only [`Zone::usable_holes`]; each hole
    /// that breaks the rule is drawn as copper (the valid ones still cut
    /// out), and the app reports it when the board is opened (#897).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<Vec<Point>>,
    #[serde(default)]
    pub priority: u32,
    #[serde(default)]
    pub fill_type: String,
    #[serde(default)]
    pub thermal_relief: bool,
    #[serde(default)]
    pub thermal_gap: f64,
    #[serde(default)]
    pub thermal_width: f64,
    #[serde(default)]
    pub clearance: f64,
    /// The board-edge clearance a pour keeps from the outline and the
    /// through cutouts, mm (#4380): when set, it takes the place of the
    /// board's edge rule for this pour, smaller or larger; unset, the pour
    /// follows the rule ([`Zone::pour_edge_clearance_mm`]). Not written when
    /// unset (`snxpcb/1.26`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge_clearance: Option<f64>,
    #[serde(default)]
    pub min_thickness: f64,
    /// A pour's islands whose area inside the outline (holes not
    /// subtracted) is smaller than this, in mm², are dropped from its fill
    /// (#4322); 0 keeps every island. Not written when 0.
    #[serde(default, skip_serializing_if = "crate::zone_pour::is_unset_area")]
    pub min_island_area: f64,
    /// Copper of the pour's fill narrower than this, in mm, is cut away
    /// before islands are removed (#4371); 0 cuts nothing. Not written
    /// unless above 0 (a negative or non-finite width cuts nothing).
    #[serde(default, skip_serializing_if = "crate::zone_pour::is_no_neck_width")]
    pub neck_width: f64,
    /// A pour drops the islands of its fill that touch no copper of its
    /// net. Not written when off.
    #[serde(default, skip_serializing_if = "crate::zone_pour::is_off")]
    pub remove_dead_islands: bool,
    /// A shelved pour keeps its outline and settings but holds no copper:
    /// it is not filled and clears nothing (#2523). Not written when off.
    #[serde(default, skip_serializing_if = "crate::zone_pour::is_off")]
    pub shelved: bool,
    /// An unfilled pour keeps its outline and settings but holds no copper
    /// and clears nothing until the next Repour, which clears the flag
    /// (#2506). Unlike a shelved pour it counts as not filled. Not written
    /// when off.
    #[serde(default, skip_serializing_if = "crate::zone_pour::is_off")]
    pub unfilled: bool,
    /// The copper the pour's source file stored, for a pour imported with
    /// its fill (#4540): used as it is until a Repour or an edit that
    /// reaches the pour fills it here, which sets it to `None`
    /// (`crate::zone_source_fill`). Not written when `None` (`snxpcb/1.30`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_fill: Option<Vec<crate::zone_source_fill::SourceFillPiece>>,
    /// How a pour's fill shapes the convex corners of its outline (#2578).
    /// Not written when Sharp.
    #[serde(
        default,
        skip_serializing_if = "crate::zone_pour_shape::PourCorners::is_sharp"
    )]
    pub corners: crate::zone_pour_shape::PourCorners,
    /// The radius of a Rounded corner or the cut of a Chamfer, in mm. Not
    /// written when 0.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub corner_size: f64,
    /// Solid or hatched copper (#2579). Not written when Solid.
    #[serde(
        default,
        skip_serializing_if = "crate::zone_pour_shape::PourFillMode::is_solid"
    )]
    pub fill_mode: crate::zone_pour_shape::PourFillMode,
    /// A hatched pour's line width and the gap between lines, in mm; 0
    /// uses the default (`zone_pour_shape`). Not written when 0.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub hatch_width: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub hatch_gap: f64,
    /// The Net Blanket Update PCB made this pour from (#2664). Not written
    /// when `None`; a value this build cannot read is `None` here and kept
    /// as a foreign key.
    #[serde(
        default,
        deserialize_with = "crate::zone_blanket::lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub blanket: Option<crate::zone_blanket::BlanketPourLink>,
    /// What a keepout zone keeps out (#4355); `None` is all copper, as
    /// every keepout zone was before. Read only on a keepout zone; not
    /// written when `None`, so such a zone saves as it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keepout_forbids: Option<crate::sketch::attr::KeepoutKinds>,
    /// A locked area refuses a move, a delete and an edit until it is
    /// unlocked (#2582); a Repour still fills it. Not written when off.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    /// Keys in this zone's `[[zones]]` table that this build does not
    /// recognise, kept so a save re-emits them: a zone field added by a
    /// later build (as `holes` was in #818) survives a re-save here (#883).
    ///
    /// Unlike `Pad` and `Footprint`, whose foreign keys come from an
    /// `[extras.*]` table, a zone is its own TOML table, so the bag is
    /// flattened straight into it. Two side effects on the JSON path (tests
    /// only today): the foreign keys serialise at the zone's top level rather
    /// than under `"unknown"`, and a `null` foreign value does not
    /// deserialise, since TOML has no null.
    #[serde(flatten)]
    pub unknown: UnknownFields,
}

// ---------------------------------------------------------------------------
// Board-level graphics and text
// ---------------------------------------------------------------------------

/// A board drawing on a non-copper layer: a line, arc, circle, rectangle or
/// text frame (#2424; kinds in [`crate::pcb_graphic`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoardGraphic {
    /// Shares the board's one id space with the other board items. A file
    /// written before #2424 has none; loading derives one per drawing.
    #[serde(default)]
    pub uuid: Uuid,
    #[serde(default)]
    pub graphic_type: String,
    #[serde(default)]
    pub layer: String,
    #[serde(default)]
    pub width: f64,
    pub start: Option<Point>,
    pub end: Option<Point>,
    pub center: Option<Point>,
    #[serde(default)]
    pub radius: f64,
    #[serde(default)]
    pub points: Vec<Point>,
    /// A text frame's text; `\n` breaks a line. Not written when empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// A text frame's text height in mm. Not written when 0.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub font_size: f64,
    /// A locked drawing refuses a move, a delete and an edit until it is
    /// unlocked (#2582). Not written when off.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    /// A line's end cap (#2575); other kinds draw Round
    /// ([`Self::drawn_end_cap`]). Not written when Round.
    #[serde(default, skip_serializing_if = "crate::pcb_end_cap::EndCap::is_round")]
    pub end_cap: crate::pcb_end_cap::EndCap,
    /// A rectangle, circle or polygon drawn filled over its area (#4324):
    /// a solder mask or paste opening, a silkscreen block. Not written when
    /// off (`snxpcb/1.23`). [`Self::drawn_filled`] says whether it is drawn
    /// so: never on copper, where a drawing is copper along its stroke.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub filled: bool,
}

fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoardText {
    pub uuid: Uuid,
    #[serde(default)]
    pub text: String,
    pub position: Point,
    #[serde(default)]
    pub layer: String,
    #[serde(default)]
    pub font_size: f64,
    #[serde(default)]
    pub rotation: f64,
    /// A locked string refuses a move, a delete and an edit until it is
    /// unlocked (#2582). Not written when off.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    /// Its TrueType family, weight, slant and inversion (#4383), each key
    /// in the string's own table and written only when set.
    #[serde(flatten)]
    pub face: crate::pcb_text_face::BoardTextFace,
    /// Whether the string reads mirrored whatever its layer's side (#4503);
    /// `None` follows the side: mirrored on a bottom-side layer. Written
    /// only when set (`snxpcb/1.33`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirrored: Option<bool>,
    /// Derived, never saved: the glyphs of `face`'s family as `update` drew
    /// them from the face's bytes, read in a Task (#4383; `signex-batch`
    /// fills it the same way before it builds). None until then, or when
    /// the family is not found; read through [`BoardText::glyphs`], which
    /// ignores glyphs drawn for another content, family or size. Not
    /// compared: two strings differing only here are equal.
    #[serde(skip)]
    pub drawn_glyphs: Option<std::sync::Arc<crate::pcb_text_face::DrawnGlyphs>>,
}

impl PartialEq for BoardText {
    fn eq(&self, other: &Self) -> bool {
        self.uuid == other.uuid
            && self.text == other.text
            && self.position == other.position
            && self.layer == other.layer
            && self.font_size == other.font_size
            && self.rotation == other.rotation
            && self.locked == other.locked
            && self.face == other.face
            && self.mirrored == other.mirrored
    }
}

impl BoardText {
    /// The glyphs its TrueType family draws, when `update` drew them for
    /// what the string holds now; None for stroke text, for a family not
    /// found yet, for one that drew none, and for glyphs left from before
    /// an edit.
    pub fn glyphs(&self) -> Option<&crate::pcb_text_face::DrawnGlyphs> {
        self.current_glyphs().filter(|glyphs| glyphs.miss.is_none())
    }

    /// Why the string, in a TrueType family, is drawn in the stroke font,
    /// when the glyph pass said so for what it holds now.
    pub fn glyph_miss(&self) -> Option<&crate::pcb_text_face::GlyphMiss> {
        self.current_glyphs()?.miss.as_ref()
    }

    /// Whether the string is in a TrueType family and its glyphs are not
    /// worked out yet for what it holds now (no pass has run, the pass's
    /// budget ran out, or the project's fonts are still being read): what
    /// it prints as is not known, so a check of it is not complete.
    pub fn glyphs_pending(&self) -> bool {
        use crate::pcb_text_face::GlyphMiss;
        self.face.family().is_some()
            && self
                .current_glyphs()
                .is_none_or(|glyphs| glyphs.miss == Some(GlyphMiss::FontsLoading))
    }

    /// The derived glyphs, when they were worked out for what the string
    /// holds now.
    fn current_glyphs(&self) -> Option<&crate::pcb_text_face::DrawnGlyphs> {
        let glyphs = self.drawn_glyphs.as_deref()?;
        let wanted = crate::pcb_text_face::GlyphSource::of(self)?;
        (glyphs.drawn_for == wanted).then_some(glyphs)
    }
}

// ---------------------------------------------------------------------------
// Top-level board
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PcbBoard {
    pub uuid: Uuid,
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub generator: String,
    #[serde(default)]
    pub thickness: f64,
    #[serde(default)]
    pub outline: Vec<Point>,
    #[serde(default)]
    pub layers: Vec<LayerDef>,
    pub setup: Option<PcbSetup>,
    #[serde(default)]
    pub nets: Vec<NetDef>,
    #[serde(default)]
    pub footprints: Vec<Footprint>,
    #[serde(default)]
    pub segments: Vec<Segment>,
    #[serde(default)]
    pub vias: Vec<Via>,
    #[serde(default)]
    pub zones: Vec<Zone>,
    #[serde(default)]
    pub graphics: Vec<BoardGraphic>,
    #[serde(default)]
    pub texts: Vec<BoardText>,
    /// Free arcs, pads and dimensions (#2373).
    #[serde(
        default,
        skip_serializing_if = "crate::pcb_free::FreePrimitives::is_empty"
    )]
    pub free: crate::pcb_free::FreePrimitives,
    /// The board sketch (#2234) and the keepouts, cutouts, holes and
    /// V-scores it baked to; `None` for a board drawn without one. Written
    /// only through the board engine's `SetBoardSketch` command, which also
    /// writes [`Self::outline`] when the sketch owns it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sketch: Option<crate::pcb_sketch::BoardSketch>,
    /// Guides, extra grids, the sheet and naming options (#2374). Written
    /// only through the board engine's `SetBoardOptions` command.
    #[serde(
        default,
        skip_serializing_if = "crate::pcb_options::BoardOptions::is_default"
    )]
    pub options: crate::pcb_options::BoardOptions,
    /// The physical layer stack (#2401); `None` for a board whose stack was
    /// never edited, which shows [`LayerStack::derived`]. Written only
    /// through the board engine's `SetLayerStack` command.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stackup: Option<LayerStack>,
    /// Rooms (#2457): named areas holding the parts of a sheet placement.
    /// Written only through the board engine's room commands.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rooms: Vec<Room>,
    /// Keys in the `.snxpcb` manifest, `[stackup]`, `[nets]` and
    /// `[extras.board]` that this build does not recognise, kept per
    /// section so a save re-emits each where it was found. Empty for
    /// every file written by this build.
    #[serde(default, skip_serializing_if = "BoardUnknown::is_empty")]
    pub unknown: BoardUnknown,
}

impl PcbBoard {
    /// Take what loading repaired in this board (see
    /// [`SheetLoadRepair`](crate::format::SheetLoadRepair)), leaving none
    /// behind: the opener reports it once, and later reads never carry it.
    pub fn take_load_repairs(&mut self) -> Vec<crate::format::SheetLoadRepair> {
        std::mem::take(&mut self.unknown.load_repairs)
    }

    /// The thickness the outputs build with, mm: `thickness` when it is
    /// finite and above zero, else [`PCB_DEFAULT_THICKNESS_MM`]. The 3D
    /// view, the STEP model and the fabrication files all read this one.
    pub fn effective_thickness_mm(&self) -> f64 {
        if self.thickness.is_finite() && self.thickness > 0.0 {
            self.thickness
        } else {
            PCB_DEFAULT_THICKNESS_MM
        }
    }
}

// ---------------------------------------------------------------------------
// Typed layer accessors (#2173)
// ---------------------------------------------------------------------------

// Typed views of the layer strings. `None` is a name this build does not
// know; the field keeps it as written, so a save re-emits it unchanged.
macro_rules! impl_pcb_layer {
    ($($ty:ty => $field:ident),+ $(,)?) => {
        $(impl $ty {
            /// The typed layer, or `None` for a name this build does not know.
            pub fn pcb_layer(&self) -> Option<PcbLayer> {
                parse_pcb_layer(&self.$field)
            }
        })+
    };
}

macro_rules! impl_pcb_layers {
    ($($ty:ty),+ $(,)?) => {
        $(impl $ty {
            /// The typed layers in order; `None` for a name this build does
            /// not know.
            pub fn pcb_layers(&self) -> impl Iterator<Item = Option<PcbLayer>> + '_ {
                self.layers.iter().map(|name| parse_pcb_layer(name))
            }
        })+
    };
}

impl_pcb_layer!(
    LayerDef => name,
    FpGraphic => layer,
    Footprint => layer,
    Segment => layer,
    Zone => layer,
    BoardGraphic => layer,
    BoardText => layer,
);

impl_pcb_layers!(Pad, Via);
