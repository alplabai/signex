//! What the primitive panels show, copied from the board by the app
//! (`app/handlers/pcb_primitive`) so the views stay pure.

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

use pcb_geom::ItemRef;
use signex_engine::pcb::draw::ArcMode;
use signex_engine::pcb::via_types::{SizeOverride, ViaTypeKey};
use signex_types::pcb::{MaskExpansion, PadShape, ViaType};
use signex_types::pcb_dimension_kind::DimensionKind;
use signex_types::pcb_dimension_style::{
    ArrowStyle, BoardFont, DimensionTextPosition, DimensionUnits,
};
use signex_types::pcb_dimension_value::DatumAxis;
use signex_types::pcb_end_cap::EndCap;
use signex_types::pcb_graphic::BoardGraphicKind;
use signex_types::pcb_layer::{BoardSide, CopperLayer, PcbLayer};
use signex_types::pcb_pad_mask::MaskValue;
use signex_types::pcb_stack::StackMode;
use signex_types::pcb_text_face::InvertedBox;
use signex_types::pcb_via_protection::ViaProtection;
use signex_types::zone_pour_shape::{PourCorners, PourFillMode};

/// The board and the selected items a panel was built for. Every edit
/// message carries it, so a selection change in between cannot send the
/// edit to other items. No items: the object the placement tool armed on
/// the board is about to place (#2393).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrimitiveTarget {
    pub board: PathBuf,
    pub items: Vec<ItemRef>,
}

impl PrimitiveTarget {
    /// The object the tool armed on `board` places next.
    pub fn placement(board: PathBuf) -> Self {
        Self {
            board,
            items: Vec::new(),
        }
    }

    /// Whether the panel shows the object about to be placed: its edits set
    /// the tool's values, not the board.
    pub fn is_placement(&self) -> bool {
        self.items.is_empty()
    }
}

/// A typed field of a primitive panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PrimitiveField {
    /// The location x: a track selection's corner, a via's or pad's centre.
    X,
    Y,
    Width,
    StartX,
    StartY,
    EndX,
    EndY,
    Diameter,
    HoleSize,
    /// A via's finished hole: Enter sets the drill that leaves it.
    FinishedHole,
    Designator,
    Rotation,
    SizeX,
    SizeY,
    /// A target length for a track's net (#2389): Enter tunes the track to
    /// reach it. Not a value the track holds.
    TuneLength,
    /// A polygon pour's clearance from other nets.
    Clearance,
    /// A polygon pour's own board-edge clearance (#4380); empty follows the
    /// board's edge rule.
    EdgeClearance,
    /// A polygon pour's minimum copper width.
    MinThickness,
    /// A via's diameter or a pad's x size on one copper layer (#2401).
    LayerSize(CopperLayer),
    /// A pad's y size on one copper layer.
    LayerSizeY(CopperLayer),
    /// A track's paste mask expansion (#2378).
    PasteMask,
    /// A track's solder mask expansion.
    SolderMask,
    /// A via's top solder mask expansion.
    SolderMaskTop,
    SolderMaskBottom,
    /// A string's text (#2373).
    Text,
    /// A string's or dimension's text height.
    TextHeight,
    /// An arc's radius and the angles it runs between, read from the board
    /// origin with Y up.
    Radius,
    StartAngle,
    EndAngle,
    /// How far a dimension's line stands off what it measures.
    Offset,
    /// A dimension's line width.
    LineWidth,
    /// The decimals a dimension's value shows.
    Precision,
    /// A polygon pour's priority, a whole number (#2216).
    Priority,
    /// A polygon pour's corner radius or chamfer, in mm (#2578).
    CornerSize,
    /// A hatched pour's line width and the gap between lines, in mm (#2579).
    HatchWidth,
    HatchGap,
    /// The smallest island a polygon pour keeps, in mm² (#2216).
    MinIslandArea,
    /// The width under which a polygon pour cuts its copper away, in mm
    /// (#4371).
    NeckWidth,
    /// A polygon pour's thermal relief spoke width and air gap, mm (#2580).
    ThermalSpokeWidth,
    ThermalAirGap,
    /// An arc's or circle's centre on a board drawing (#2424).
    CenterX,
    CenterY,
    /// A dimension's arrowheads, text, Manual text point and extension
    /// lines, in mm (#2868).
    ArrowLength,
    ArrowWidth,
    TextWidth,
    TextGap,
    TextAlong,
    TextAcross,
    ExtensionOffset,
    ExtensionOvershoot,
    ExtensionWidth,
    /// Text written before and after a dimension's value.
    Prefix,
    Suffix,
    /// A string's TrueType family, typed as text; blank is the stroke font
    /// (#4383).
    FontFamily,
    /// How far an inverted string's box reaches past its text, mm.
    InvertedMargin,
}

/// An on / off setting of a track or via (#2378).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PrimitiveFlag {
    Locked,
    TentedTop,
    TentedBottom,
    FromHoleEdge,
    /// A string's bold, italic and inverted settings (#4383).
    Bold,
    Italic,
    Inverted,
}

/// One side's mask settings the selected vias share; `None` where they
/// differ.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MaskSideFacts {
    pub expansion: Option<MaskExpansion>,
    pub tented: Option<bool>,
}

impl PrimitiveField {
    /// A field typed as text, not as a number.
    pub fn is_text(self) -> bool {
        matches!(
            self,
            Self::Designator | Self::Text | Self::Prefix | Self::Suffix | Self::FontFamily
        )
    }

    /// A mask expansion field: a typed number sets a manual expansion.
    pub fn is_mask(self) -> bool {
        matches!(
            self,
            Self::PasteMask | Self::SolderMask | Self::SolderMaskTop | Self::SolderMaskBottom
        )
    }
}

/// A net in the Net dropdown; 0 is No Net.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetChoice {
    pub number: u32,
    pub label: String,
}

impl fmt::Display for NetChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label)
    }
}

/// A layer in an area's Layer dropdown: copper, or for a keepout also a
/// keep-out layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AreaLayerChoice {
    pub layer: PcbLayer,
    pub label: String,
}

impl fmt::Display for AreaLayerChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label)
    }
}

/// What kind of area a zone is, as the panel names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneKind {
    Fill,
    Region,
    Pour,
    Keepout,
    /// A pour cutout (#2871): an area the pours on its layer leave empty.
    Cutout,
}

impl ZoneKind {
    /// Whether the area is copper (it has a net).
    pub fn is_copper(self) -> bool {
        !matches!(self, Self::Keepout | Self::Cutout)
    }
}

/// A copper layer in the Layer dropdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerChoice {
    pub layer: CopperLayer,
    pub label: String,
}

impl fmt::Display for LayerChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label)
    }
}

/// A pad shape in the Shape dropdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapeChoice {
    pub shape: PadShape,
    pub label: String,
}

impl fmt::Display for ShapeChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label)
    }
}

/// One row of a via's or pad's per-layer sizes (#2401): the layer it sets
/// (any inner layer stands for Middle), its label, and the shared sizes.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerSizeRow {
    pub layer: CopperLayer,
    pub label: String,
    /// A via's diameter or a pad's x size.
    pub x: Option<f64>,
    /// A pad's y size; `None` for a via.
    pub y: Option<f64>,
}

/// Whether the selection can be edited, and if not why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Editability {
    Editable,
    /// A pad's footprint is locked.
    Locked,
    /// A selected track or via (#2378), arc, string, dimension, drawing or
    /// copper area (#2582) is locked: only its lock acts.
    ItemLocked,
    /// The board opened read-only (a newer format).
    ReadOnly,
}

/// The Net Information section. A value the selection does not share is
/// `None` and shows blank.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NetInfo {
    /// The shared net; `Some(0)` is no net.
    pub net: Option<u32>,
    pub name: Option<String>,
    pub class: Option<String>,
    /// The routed length of the selected tracks; `None` where it does not
    /// apply (a via or pad).
    pub selected_length_mm: Option<f64>,
    /// The routed length of the shared net.
    pub total_length_mm: Option<f64>,
    pub tracks: usize,
    pub vias: usize,
    pub pads: usize,
}

/// What every primitive panel has: its target, net and panel state.
#[derive(Debug, Clone, PartialEq)]
pub struct PrimitiveCommon {
    pub target: PrimitiveTarget,
    pub editability: Editability,
    pub net_info: NetInfo,
    /// No Net first, then the board's nets by number.
    pub nets: Vec<NetChoice>,
    pub net: Option<NetChoice>,
    /// Text typed into a field and not applied yet.
    pub drafts: BTreeMap<PrimitiveField, String>,
    pub show_more: bool,
    /// The header's search text, as the search box shows it.
    pub search: String,
    /// `search` folded once: only rows whose label contains it show.
    pub needle: crate::panels::search_needle::SearchNeedle,
    /// The pick button is waiting for a click on the board.
    pub picking_net: bool,
    /// Placing is paused for these values to be edited (Tab, #2393).
    pub placement_paused: bool,
    /// The field or illustration callout under the pointer (#2523).
    pub hover: signex_widgets::property_illustration::IllustrationHover,
    /// The "Not stored yet" group is open.
    pub unstored_open: bool,
    /// Locked and total items of a selection only partly locked; `None`
    /// when all or none are locked, or the kind stores no lock.
    pub locked_count: Option<(usize, usize)>,
    /// The lock the selected items share (#2582); `None` where they
    /// differ. `Some(false)` for a kind that stores no lock.
    pub locked: Option<bool>,
}

impl PrimitiveCommon {
    pub fn is_editable(&self) -> bool {
        self.editability == Editability::Editable
    }

    /// Whether the lock of the selected items acts: anything but a
    /// read-only board.
    pub fn can_toggle_lock(&self) -> bool {
        matches!(
            self.editability,
            Editability::Editable | Editability::ItemLocked
        )
    }

    /// Whether a row labelled `label` passes the search.
    pub fn shows(&self, i18n: &signex_i18n::I18n, label: &str) -> bool {
        self.needle.finds(i18n, label)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrackFacts {
    pub common: PrimitiveCommon,
    /// The lower-left corner of the selection's ends.
    pub location: Option<(f64, f64)>,
    pub layer: Option<LayerChoice>,
    /// The board's copper layers, top to bottom.
    pub layers: Vec<LayerChoice>,
    pub width: Option<f64>,
    /// The end cap the tracks share (#2575); `None` where they differ.
    pub end_cap: Option<EndCap>,
    pub start: (Option<f64>, Option<f64>),
    pub end: (Option<f64>, Option<f64>),
    pub length_mm: Option<f64>,
    /// The lock and masks the tracks share; `None` where they differ.
    pub locked: Option<bool>,
    pub paste_mask: Option<MaskExpansion>,
    pub solder_mask: Option<MaskExpansion>,
    /// Tented Top and Bottom the tracks share (#2581); `None` where they
    /// differ.
    pub tented: (Option<bool>, Option<bool>),
    /// Whether some track is not tented on the side its copper faces, so
    /// the solder mask Source and Expansion have an opening to size.
    pub mask_open: bool,
    /// The differential pair the tracks belong to (#2585); `None` for
    /// tracks of no pair, of two pairs, or while placing.
    pub pair: Option<PairFacts>,
}

/// The pair of a track selection (#2585, mockup row 95): its name, the
/// paired net and the gap, and the tracks a Width edit reaches.
#[derive(Debug, Clone, PartialEq)]
pub struct PairFacts {
    /// What the two net names share (`USB_D`).
    pub name: String,
    pub positive: String,
    pub negative: String,
    /// The other net of the shown one; `None` when the selection holds
    /// tracks of both nets (the row then names both).
    pub paired_net: Option<String>,
    /// The copper gap every selected track keeps to its partner, in mm;
    /// `None` when one has no partner or the gaps differ.
    pub gap_mm: Option<f64>,
    /// The selected tracks and their partners, in board order: a Width
    /// edit of a pair reaches both tracks (#2585).
    pub tracks: Vec<uuid::Uuid>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ViaFacts {
    pub common: PrimitiveCommon,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub diameter: Option<f64>,
    pub hole: Option<f64>,
    /// Its span name, "Thru 1:4"; `None` when the vias differ.
    pub span: Option<String>,
    /// The top and bottom layer the vias share (#2407).
    pub span_ends: (Option<LayerChoice>, Option<LayerChoice>),
    /// The board's copper layers, top to bottom.
    pub layers: Vec<LayerChoice>,
    pub locked: Option<bool>,
    /// How the vias size their copper by layer (#2401).
    pub mode: Option<StackMode>,
    pub layer_sizes: Vec<LayerSizeRow>,
    pub top: MaskSideFacts,
    pub bottom: MaskSideFacts,
    pub from_hole_edge: Option<bool>,
    /// The board's via types (mockup row 96): those the Layer Stack stores,
    /// then those derived from its other vias, through types first (#2576).
    pub types: Vec<ViaTypeChoice>,
    /// The type the vias share; `None` when they differ or match none.
    pub via_type: Option<ViaTypeChoice>,
    /// The diameter and drill of `via_type`.
    pub type_size: Option<(f64, f64)>,
    /// Whether the vias' diameter or drill differs from their type's.
    pub overridden: Option<bool>,
    /// Which of those sizes differ, as the engine judges it
    /// (`via_types::overridden_fields`, #2735): what the Diameter and Drill
    /// rows read. Filled with `overridden`, from the same judgement.
    pub overridden_sizes: Option<SizeOverride>,
    /// The protection the vias share (IPC-4761): fill, plug side, cap and
    /// tenting, each stored per via (#2576).
    pub protection: Option<ViaProtection>,
    /// The drill pair, "Through 1–4".
    pub drill_pair: Option<String>,
    /// The drill less the plating.
    pub finished_hole: Option<f64>,
    /// The smallest drill the vias are held to: the written design rule's
    /// for them, as the check applies it, else the board setup's (#2735).
    pub min_drill: Option<f64>,
    /// Whether the vias reach the Top and the Bottom layer.
    pub reaches: (bool, bool),
    /// The copper layer the illustration's top view shows.
    pub view_layer: Option<CopperLayer>,
    /// The side view (#3618); `None` when the vias differ in span or
    /// removed rings.
    pub side: Option<SideViewFacts>,
}

/// The side view of a placed via or through-hole pad (#3618, mockup row
/// 96b): the board's copper rows, the drilled span and the rows whose ring
/// was removed (#3499). Rows are 0-based, top first.
#[derive(Debug, Clone, PartialEq)]
pub struct SideViewFacts {
    /// Each copper layer and the dielectric under it, mm.
    pub copper: Vec<(CopperLayer, f64)>,
    pub span: (usize, usize),
    /// The rows of the span whose ring takes effect as removed; a stale
    /// token draws none.
    pub bare_rows: Vec<usize>,
    /// The drilled depth, mm.
    pub depth_mm: f64,
    pub is_micro: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PadFacts {
    pub common: PrimitiveCommon,
    pub designator: Option<String>,
    /// The pad's layer as shown, with the layer its chip is coloured by.
    pub layer: Option<(String, Option<PcbLayer>)>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub rotation: Option<f64>,
    pub size_x: Option<f64>,
    pub size_y: Option<f64>,
    pub hole: Option<f64>,
    /// Every selected pad has a hole.
    pub has_hole: bool,
    pub shape: Option<ShapeChoice>,
    pub shapes: Vec<ShapeChoice>,
    /// How the pads size their copper by layer (#2401).
    pub mode: Option<StackMode>,
    pub layer_sizes: Vec<LayerSizeRow>,
    /// The designator of the pads' footprint, for the header pill.
    pub component_designator: Option<String>,
    /// Whether the hole is plated; `None` without a hole or when the pads
    /// differ.
    pub plated: Option<bool>,
    /// The paste and solder mask Source and Expansion (#3228).
    pub paste_mask: PadMaskFacts,
    pub solder_mask: PadMaskFacts,
    /// A plated through-hole pad's side view (#3618); `None` for any other
    /// pad, or when the pads differ in removed rings.
    pub side: Option<SideViewFacts>,
}

/// One pad mask's Source and Expansion (#3228, mockup row 97).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PadMaskFacts {
    /// The pads set their own value (`Some(true)`) or follow the rule;
    /// `None` when they differ.
    pub manual: Option<bool>,
    /// The expansion the pads are made with, from the board's resolver;
    /// `None` when they differ.
    pub value: Option<MaskValue>,
    /// Source and Expansion take edits: placed pads only, a free pad
    /// follows the rule.
    pub editable: bool,
}

/// Fills, solid regions, polygon pours or keepouts (#2393).
#[derive(Debug, Clone, PartialEq)]
pub struct ZoneFacts {
    pub common: PrimitiveCommon,
    /// The kind every selected area is; `None` when they differ.
    pub kind: Option<ZoneKind>,
    /// Every selected area is copper (has a net).
    pub is_copper: bool,
    /// Every selected area is a polygon pour.
    pub is_pour: bool,
    pub layer: Option<AreaLayerChoice>,
    /// The layers the areas can move to.
    pub layers: Vec<AreaLayerChoice>,
    /// A pour's clearance as set; 0 follows the board's.
    pub clearance: Option<f64>,
    pub min_thickness: Option<f64>,
    /// A pour's priority (#2216): a higher one fills first.
    pub priority: Option<u32>,
    /// The smallest island a pour keeps, in mm²; 0 keeps every island.
    pub min_island_area: Option<f64>,
    /// The width, in mm, under which a pour cuts its copper away before
    /// islands go; 0 cuts nothing (#4371).
    pub neck_width: Option<f64>,
    /// Whether the pours drop islands touching no copper of their net.
    pub remove_dead_islands: Option<bool>,
    /// The pours' own board-edge clearance in mm (#4380): `Some(None)` when
    /// every pour leaves it unset and follows the board's edge rule; `None`
    /// only when they differ.
    pub edge_clearance: Option<Option<f64>>,
    /// The copper the selected pours' fills hold: area in mm² and pieces;
    /// `None` while the fills of the board are not computed.
    pub copper: Option<(f64, usize)>,
    /// Whether the selected pours are shelved (#2523); `None` when they
    /// differ or an area is not a pour.
    pub shelved: Option<bool>,
    /// How the pours shape their corners and the size, in mm (#2578);
    /// `None` where they differ.
    pub corners: Option<PourCorners>,
    pub corner_size: Option<f64>,
    /// Solid or hatched (#2579), and the hatch line width and gap in mm the
    /// fill uses (a stored 0 shows the default); `None` where they differ.
    pub fill_mode: Option<PourFillMode>,
    pub hatch_width: Option<f64>,
    pub hatch_gap: Option<f64>,
    /// The thermal relief the pours store: on, spoke width and air gap in
    /// mm; `None` when they differ. While on, the fill joins the pads of
    /// the pour's net through spokes (#2580).
    pub thermal: Option<(bool, f64, f64)>,
    /// The Copper card's menu of board-wide pour commands is open.
    pub menu_open: bool,
    /// Why a selected pour has no fill, when one has none.
    pub unfilled: Option<pcb_geom::Unfilled>,
    /// The vertices and the area in mm² of one selected area; `None` for
    /// several (#2871: a pour cutout's panel shows them).
    pub outline: Option<(usize, f64)>,
    /// What the selected keepouts keep out (#4355), kind by kind, all
    /// copper for one with no set of its own; `None` when an area is not a
    /// keepout.
    pub keepout_kinds: Option<signex_types::zone_keepout::SharedKeepoutKinds>,
}

/// Free arcs (#2373). Positions and angles are read from the board origin
/// with Y up; the arc runs counter-clockwise from start to end angle.
#[derive(Debug, Clone, PartialEq)]
pub struct ArcFacts {
    pub common: PrimitiveCommon,
    /// Every selected arc is on copper (has a net).
    pub is_copper: bool,
    pub layer: Option<AreaLayerChoice>,
    pub layers: Vec<AreaLayerChoice>,
    pub center: (Option<f64>, Option<f64>),
    pub radius: Option<f64>,
    pub start_angle: Option<f64>,
    pub end_angle: Option<f64>,
    pub width: Option<f64>,
    /// The end cap the arcs share (#2575); `None` where they differ.
    pub end_cap: Option<EndCap>,
    pub length_mm: Option<f64>,
    /// How the Arc tool draws its next arc; `None` for placed arcs.
    pub mode: Option<ArcMode>,
}

/// Board strings (#2373).
#[derive(Debug, Clone, PartialEq)]
pub struct TextFacts {
    pub common: PrimitiveCommon,
    pub text: Option<String>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub height: Option<f64>,
    pub rotation: Option<f64>,
    pub layer: Option<AreaLayerChoice>,
    /// The layers that take text.
    pub layers: Vec<AreaLayerChoice>,
    /// The strings' face; each `None` where they differ.
    pub face: TextFaceFacts,
    /// The strings' own mirror (#4503): `Some(None)` when they all follow
    /// their layer's side; `None` where they differ.
    pub mirror: Option<Option<bool>>,
    /// A footprint's free text (#4582): its words and place are the
    /// footprint's and show read-only; its face and mirror are its own.
    pub in_footprint: bool,
}

/// The face settings the selected strings share (#4383); `None` where they
/// differ. A shared stroke font reads as an empty family.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextFaceFacts {
    pub font: Option<String>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub inverted: Option<bool>,
    /// The strings' own inverted margin, mm: `Some(None)` when they all
    /// follow the default share of their height.
    pub margin: Option<Option<f64>>,
    /// The default margin they draw with when they follow it, mm.
    pub default_margin: Option<f64>,
    /// The strings' saved inverted box (#4585): `Some(None)` when none
    /// saves one.
    pub inverted_box: Option<Option<InvertedBox>>,
}

impl TextFacts {
    /// Whether the strings read mirrored on the board, by the rule
    /// `pcb_geom::board_text_placement` draws them by: their shared own
    /// mirror, else a shared layer on the bottom side (mockup row 100,
    /// #4503). Strings whose mirrors differ are not.
    pub fn is_mirrored(&self) -> bool {
        match self.mirror {
            Some(Some(own)) => own,
            Some(None) => (self.layer.as_ref())
                .is_some_and(|choice| choice.layer.side() == Some(BoardSide::Bottom)),
            None => false,
        }
    }

    /// Whether the strings read mirrored because they follow a bottom-side
    /// layer: the fact the panel states under the layer.
    pub fn is_mirrored_by_side(&self) -> bool {
        self.mirror == Some(None) && self.is_mirrored()
    }
}

/// Board dimensions (#2373).
#[derive(Debug, Clone, PartialEq)]
pub struct DimensionFacts {
    pub common: PrimitiveCommon,
    /// The kind the selected dimensions share (#2507); `None` where they
    /// differ.
    pub kind: Option<DimensionKind>,
    pub start: (Option<f64>, Option<f64>),
    pub end: (Option<f64>, Option<f64>),
    pub offset: Option<f64>,
    pub line_width: Option<f64>,
    pub text_height: Option<f64>,
    pub precision: Option<u8>,
    /// The value as drawn.
    pub value: Option<String>,
    pub layer: Option<AreaLayerChoice>,
    /// The layers that take text.
    pub layers: Vec<AreaLayerChoice>,
    /// Arrows, text, extension lines and number format (#2868).
    pub style: DimensionStyleFacts,
    /// The note the selected leaders share (#2906); `None` where they
    /// differ, empty for no note.
    pub note: Option<String>,
    /// The axis the selected datum dimensions share (#2906), X when unset;
    /// `None` where they differ.
    pub axis: Option<DatumAxis>,
}

/// The look the selected dimensions share (#2868); `None` where they
/// differ. Lengths are mm.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DimensionStyleFacts {
    pub arrow_style: Option<ArrowStyle>,
    pub arrow_length: Option<f64>,
    pub arrow_width: Option<f64>,
    pub font: Option<BoardFont>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub text_width: Option<f64>,
    pub text_position: Option<DimensionTextPosition>,
    pub text_gap: Option<f64>,
    /// The Manual text point, along and across the dimension line.
    pub text_at: (Option<f64>, Option<f64>),
    pub extension_offset: Option<f64>,
    pub extension_overshoot: Option<f64>,
    pub extension_width: Option<f64>,
    pub unit: Option<DimensionUnits>,
    pub show_unit: Option<bool>,
    pub prefix: Option<String>,
    pub suffix: Option<String>,
    pub trailing_zeros: Option<bool>,
}

/// Board drawings (#2424): lines, arcs, circles, rectangles and text
/// frames. Coordinates are shown from the board origin, Y up. A value the
/// drawings do not share is `None`.
#[derive(Debug, Clone, PartialEq)]
pub struct GraphicFacts {
    pub common: PrimitiveCommon,
    /// The kind every selected drawing is; `None` when they differ.
    pub kind: Option<BoardGraphicKind>,
    pub layer: Option<AreaLayerChoice>,
    /// The layers a drawing can move to.
    pub layers: Vec<AreaLayerChoice>,
    pub width: Option<f64>,
    /// The end cap the lines share (#2575); `None` where they differ.
    pub end_cap: Option<EndCap>,
    /// Whether every drawing may be filled: a rectangle, circle or polygon
    /// off copper (#4324). The Filled row shows only then.
    pub takes_fill: bool,
    /// Whether they are filled; `None` where they differ.
    pub filled: Option<bool>,
    pub start: (Option<f64>, Option<f64>),
    pub end: (Option<f64>, Option<f64>),
    pub center: (Option<f64>, Option<f64>),
    pub radius: Option<f64>,
    /// A text frame's text as the field shows it (`\n` for a line break).
    pub text: Option<String>,
    pub text_height: Option<f64>,
}

/// The selection the Properties panel shows as a primitive. A free pad
/// shows the pad panel.
#[derive(Debug, Clone, PartialEq)]
pub enum PcbPrimitiveFacts {
    Track(TrackFacts),
    Via(ViaFacts),
    Pad(PadFacts),
    Zone(ZoneFacts),
    Arc(ArcFacts),
    Text(TextFacts),
    Dimension(DimensionFacts),
    Graphic(GraphicFacts),
}

impl PcbPrimitiveFacts {
    pub fn common(&self) -> &PrimitiveCommon {
        match self {
            Self::Track(f) => &f.common,
            Self::Via(f) => &f.common,
            Self::Pad(f) => &f.common,
            Self::Zone(f) => &f.common,
            Self::Arc(f) => &f.common,
            Self::Text(f) => &f.common,
            Self::Dimension(f) => &f.common,
            Self::Graphic(f) => &f.common,
        }
    }

    pub fn common_mut(&mut self) -> &mut PrimitiveCommon {
        match self {
            Self::Track(f) => &mut f.common,
            Self::Via(f) => &mut f.common,
            Self::Pad(f) => &mut f.common,
            Self::Zone(f) => &mut f.common,
            Self::Arc(f) => &mut f.common,
            Self::Text(f) => &mut f.common,
            Self::Dimension(f) => &mut f.common,
            Self::Graphic(f) => &mut f.common,
        }
    }
}

/// The value `values` share, or `None` when they differ or there are none.
pub fn shared<T: PartialEq>(mut values: impl Iterator<Item = T>) -> Option<T> {
    let first = values.next()?;
    values.all(|v| v == first).then_some(first)
}

/// A via type in the Via Type dropdown (mockup row 96).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViaTypeChoice {
    /// What picking it applies; also how the board's vias are matched to it.
    pub key: ViaTypeKey,
    /// Its span name, "Thru 1:4".
    pub name: String,
    /// Its kind, span, sizes and protection class, "Through 1:4 · 0.6/0.3 ·
    /// Type I-b".
    pub spec: String,
    pub kind: ViaType,
    /// The dropdown entry: name and spec.
    pub label: String,
}
