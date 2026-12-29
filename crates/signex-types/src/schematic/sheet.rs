//! Placed schematic-sheet elements and the sheet container.

use super::*;
use crate::format::{SheetUnknown, UnknownColumns, UnknownFields};

// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Wire {
    pub uuid: Uuid,
    pub start: Point,
    pub end: Point,
    /// Stroke width in mm. 0.0 = use schematic default (~0.15mm).
    #[serde(default)]
    pub stroke_width: f64,
    /// Own colour; `None` draws in the theme's wire colour. It wins over a
    /// per-net colour and a net class colour (docs/DECISIONS.md, "Wire colour").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<crate::theme::Color>,
    /// Frozen against every edit until unlocked (#1573); see `Symbol::locked`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub locked: bool,
    /// TSV columns this build does not recognise, kept per row so a
    /// save re-emits them (see [`UnknownColumns`]).
    #[serde(default, skip_serializing_if = "UnknownColumns::is_empty")]
    pub unknown_columns: UnknownColumns,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Junction {
    pub uuid: Uuid,
    pub position: Point,
    /// 0.0 means use the theme default size.
    #[serde(default)]
    pub diameter: f64,
    /// `true` when this dot was minted by the wire-junction autoplacer
    /// (`reconcile_wire_junctions` / `junctions_for_wire` in
    /// `signex-engine`) rather than placed by the user. Minted dots are
    /// re-validated on every wire-geometry command and removed once no
    /// wire meeting justifies them any more; a user-placed dot — which
    /// includes every junction in a `.snxsch` written before this field
    /// existed, via the `#[serde(default)]` below — is left alone even
    /// if it no longer sits on a wire (issue #422).
    #[serde(default)]
    pub minted: bool,
    /// Keys in this junction's `[extras.junctions.<uuid>]` table that this
    /// build does not recognise, kept so a save re-emits them (#1874).
    #[serde(default, skip_serializing_if = "UnknownFields::is_empty")]
    pub unknown: UnknownFields,
    /// TSV columns this build does not recognise, kept per row so a
    /// save re-emits them (see [`UnknownColumns`]).
    #[serde(default, skip_serializing_if = "UnknownColumns::is_empty")]
    pub unknown_columns: UnknownColumns,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Label {
    pub uuid: Uuid,
    pub text: String,
    pub position: Point,
    #[serde(default)]
    pub rotation: f64,
    pub label_type: LabelType,
    #[serde(default)]
    pub shape: String,
    #[serde(default)]
    pub font_size: f64,
    /// Font family the author chose for this label, `None` to inherit the
    /// sheet default (see [`crate::font`]). On disk it is an optional
    /// `font_family` TSV column, present only when some label sets one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    /// Bold and italic (#4394); on disk the optional `text_style` column,
    /// present only when some label sets one.
    #[serde(default, skip_serializing_if = "TextStyle::is_plain")]
    pub style: TextStyle,
    #[serde(default)]
    pub justify: HAlign,
    #[serde(default = "default_label_v_align")]
    pub justify_v: VAlign,
    /// Frozen against every edit until unlocked (#1573); see `Symbol::locked`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub locked: bool,
    /// TSV columns this build does not recognise, kept per row so a
    /// save re-emits them (see [`UnknownColumns`]).
    #[serde(default, skip_serializing_if = "UnknownColumns::is_empty")]
    pub unknown_columns: UnknownColumns,
}

impl Label {
    /// A new label with a fresh id and the stock look: no rotation, no shape,
    /// [`SCHEMATIC_TEXT_MM`] text, left-aligned, sitting on its anchor. Use
    /// struct update (`Label { rotation, ..Label::new(..) }`) to change more.
    pub fn new(text: impl Into<String>, position: Point, label_type: LabelType) -> Self {
        Self::with_id(Uuid::now_v7(), text, position, label_type)
    }

    /// [`Label::new`] under the caller's id `uuid`: the engine mints none
    /// (ADR-0006), so it builds labels this way.
    pub fn with_id(
        uuid: Uuid,
        text: impl Into<String>,
        position: Point,
        label_type: LabelType,
    ) -> Self {
        Self {
            uuid,
            text: text.into(),
            position,
            rotation: 0.0,
            label_type,
            shape: String::new(),
            font_size: SCHEMATIC_TEXT_MM,
            font_family: None,
            style: Default::default(),
            justify: HAlign::Left,
            justify_v: VAlign::Bottom,
            locked: false,
            unknown_columns: UnknownColumns::default(),
        }
    }

    /// The sheet-port name this label exposes to a parent sheet, or `None`
    /// when it is not a port label (only Hierarchical and Global labels cross
    /// a sheet boundary) or its text is blank. The single predicate +
    /// normaliser the engine's port collector, the netlist stitcher and the
    /// ERC hierarchy rule all share (#359).
    pub fn port_name(&self) -> Option<&str> {
        sheet_port_name(self.label_type, &self.text)
    }
}

/// [`Label::port_name`] for callers that hold a label's kind and text
/// separately (e.g. the ERC snapshot).
pub fn sheet_port_name(label_type: LabelType, text: &str) -> Option<&str> {
    match label_type {
        LabelType::Hierarchical | LabelType::Global => normalize_port_name(text),
        LabelType::Net | LabelType::Power => None,
    }
}

/// Canonical form of a sheet port / sheet pin name: surrounding whitespace is
/// not part of the name, and a blank name is no name at all: the
/// [`net_join_key`](super::net_join_key) every net name joins by.
pub fn normalize_port_name(text: &str) -> Option<&str> {
    super::net_join_key(text)
}

fn default_label_v_align() -> VAlign {
    VAlign::Bottom
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoConnect {
    pub uuid: Uuid,
    pub position: Point,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextNote {
    pub uuid: Uuid,
    pub text: String,
    pub position: Point,
    #[serde(default)]
    pub rotation: f64,
    #[serde(default)]
    pub font_size: f64,
    /// Font family the author chose for this text, `None` to inherit the
    /// sheet default (see [`crate::font`]). Never rewritten when the family
    /// is not installed: resolution happens at render time only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    /// Bold and italic (#4394); on disk in `note_styles` of the sheet's
    /// extras, beside the note family.
    #[serde(default, skip_serializing_if = "TextStyle::is_plain")]
    pub style: TextStyle,
    #[serde(default)]
    pub justify_h: HAlign,
    #[serde(default)]
    pub justify_v: VAlign,
    /// Frozen against every edit until unlocked (#1573); see `Symbol::locked`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub locked: bool,
    /// Plain or rich (Typst) text (#1114); the text is the source either way.
    #[serde(default, skip_serializing_if = "TextNoteFormat::is_plain")]
    pub format: TextNoteFormat,
    /// The Frame and Size sections of a rich note (#1114, mockup row 203);
    /// kept when the note goes back to plain, which ignores them.
    #[serde(default, skip_serializing_if = "RichNoteLayout::is_default")]
    pub rich: RichNoteLayout,
    /// Own box fill; `None` draws the theme's note fill (none for a plain
    /// note). A set fill fills the box behind the text whatever the frame.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "super::bus_style::color"
    )]
    pub fill: Option<crate::theme::Color>,
    /// Own frame line colour; `None` draws the theme's note border colour.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "super::bus_style::color"
    )]
    pub border_color: Option<crate::theme::Color>,
    /// Own text colour; `None` draws the theme's text colour.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "super::bus_style::color"
    )]
    pub text_color: Option<crate::theme::Color>,
    /// Who wrote the note: plain text, shown and edited in the inspector,
    /// not drawn on the canvas.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
}

impl TextNote {
    /// Whether the note carries a colour or a non-blank author of its own; a
    /// blank author read from a file is kept but does not count. Format:
    /// `docs/architecture/snxsch-note-format.md`, "Colours and author".
    #[must_use]
    pub fn has_own_style(&self) -> bool {
        self.fill.is_some()
            || self.border_color.is_some()
            || self.text_color.is_some()
            || self
                .author
                .as_deref()
                .is_some_and(|author| !author.trim().is_empty())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Bus {
    pub uuid: Uuid,
    pub start: Point,
    pub end: Point,
    /// Stroke width in mm; 0.0 draws at the project's bus width. Either style
    /// key makes the sheet `snxsch/1.4` (docs/FORMAT_VERSIONS.md).
    #[serde(default, skip_serializing_if = "super::bus_style::is_unset")]
    pub stroke_width: f64,
    /// Own colour; `None` draws in the theme's bus colour.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "super::bus_style::color"
    )]
    pub color: Option<crate::theme::Color>,
}

impl Bus {
    /// Whether the bus carries a width or colour of its own.
    #[must_use]
    pub fn has_own_style(&self) -> bool {
        !super::bus_style::is_unset(&self.stroke_width) || self.color.is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BusEntry {
    pub uuid: Uuid,
    pub position: Point,
    pub size: (f64, f64),
}

// ---------------------------------------------------------------------------
// Hierarchical sheets
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SheetPin {
    pub uuid: Uuid,
    pub name: String,
    #[serde(default)]
    pub direction: String,
    pub position: Point,
    #[serde(default)]
    pub rotation: f64,
    #[serde(default)]
    pub auto_generated: bool,
    #[serde(default)]
    pub user_moved: bool,
    /// Font of the entry's name (#4400); on disk in `sheet_entry_fonts` of
    /// the sheet's extras.
    #[serde(default, skip_serializing_if = "SheetTextFont::is_default")]
    pub font: SheetTextFont,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChildSheet {
    pub uuid: Uuid,
    pub name: String,
    pub filename: String,
    pub position: Point,
    pub size: (f64, f64),
    #[serde(default)]
    pub stroke_width: f64,
    #[serde(default)]
    pub fill: FillType,
    /// Optional outline colour parsed from `(stroke (color r g b a))`.
    /// `None` means "use the renderer's default for the active style".
    #[serde(default)]
    pub stroke_color: Option<StrokeColor>,
    /// Optional body fill colour parsed from `(fill (color r g b a))`.
    /// `None` means "use the renderer's default for the active style".
    #[serde(default)]
    pub fill_color: Option<StrokeColor>,
    #[serde(default)]
    pub fields_autoplaced: bool,
    #[serde(default)]
    pub pins: Vec<SheetPin>,
    #[serde(default)]
    pub instances: Vec<SheetInstance>,
    /// Set on a device sheet symbol: its child sheet is a library device
    /// schematic (#3511, `snxsch/1.13`). `None` for a project sheet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library_sheet: Option<LibrarySheetLink>,
    /// Font of the sheet symbol's name (#4400); on disk in
    /// `sheet_name_fonts` of the sheet's extras.
    #[serde(default, skip_serializing_if = "SheetTextFont::is_default")]
    pub name_font: SheetTextFont,
    /// Font of the file name, as [`Self::name_font`] (`sheet_file_fonts`).
    #[serde(default, skip_serializing_if = "SheetTextFont::is_default")]
    pub filename_font: SheetTextFont,
}

// ---------------------------------------------------------------------------
// Schematic drawing primitives
// ---------------------------------------------------------------------------

/// Optional RGBA override for an individual `SchDrawing`. `None` means
/// "use the theme's default drawing colour" — the renderer falls back to
/// `CanvasColors.outline`. Stored per-drawing so users can recolour
/// individual shapes without disturbing the sheet theme.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StrokeColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SchDrawing {
    Line {
        uuid: Uuid,
        start: Point,
        end: Point,
        #[serde(default)]
        width: f64,
        #[serde(default)]
        stroke_color: Option<StrokeColor>,
        #[serde(default, skip_serializing_if = "is_false")]
        locked: bool,
    },
    Rect {
        uuid: Uuid,
        start: Point,
        end: Point,
        #[serde(default)]
        width: f64,
        #[serde(default)]
        fill: FillType,
        #[serde(default)]
        stroke_color: Option<StrokeColor>,
        #[serde(default, skip_serializing_if = "is_false")]
        locked: bool,
    },
    Circle {
        uuid: Uuid,
        center: Point,
        radius: f64,
        #[serde(default)]
        width: f64,
        #[serde(default)]
        fill: FillType,
        #[serde(default)]
        stroke_color: Option<StrokeColor>,
        #[serde(default, skip_serializing_if = "is_false")]
        locked: bool,
    },
    Arc {
        uuid: Uuid,
        start: Point,
        mid: Point,
        end: Point,
        #[serde(default)]
        width: f64,
        #[serde(default)]
        fill: FillType,
        #[serde(default)]
        stroke_color: Option<StrokeColor>,
        #[serde(default, skip_serializing_if = "is_false")]
        locked: bool,
    },
    Polyline {
        uuid: Uuid,
        points: Vec<Point>,
        #[serde(default)]
        width: f64,
        #[serde(default)]
        fill: FillType,
        #[serde(default)]
        stroke_color: Option<StrokeColor>,
        #[serde(default, skip_serializing_if = "is_false")]
        locked: bool,
    },
    /// A cubic Bezier curve (#1267); see `drawing_bezier.rs`.
    Bezier(super::SchBezier),
    /// A measured dimension (#1267); see `drawing_dimension.rs`.
    Dimension(super::SchDimension),
    /// A table (#1300); see `sch_table.rs`.
    Table(super::SchTable),
    /// An image, a project asset (#1116); see `sch_image.rs`. Stored in
    /// the file's `images` rows, not among the drawings.
    Image(super::SchImage),
    /// An ellipse, elliptical arc or round rectangle (#1267); see
    /// `drawing_curve.rs`.
    Curve(super::SchCurve),
    /// A timing diagram (#3522); see `sch_timing.rs`. Stored in the file's
    /// `timing_diagrams` rows, not among the drawings.
    TimingDiagram(super::SchTimingDiagram),
}

// ---------------------------------------------------------------------------
// Library symbol table
// ---------------------------------------------------------------------------

/// The sheet's embedded library symbols, keyed by body ref (`<lib_id>#<hash>`; see `Symbol::body_ref`).
///
/// Reference-counted so a sheet copy (the per-frame drag preview, the engine's
/// undo snapshot) shares the table instead of deep-copying every `LibSymbol`.
/// Reads go through [`Deref`](std::ops::Deref); the first mutation of a shared
/// table copies it ([`std::sync::Arc::make_mut`]), so an edit never shows in
/// another copy. Serialises exactly like the plain map.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct LibSymbolTable(std::sync::Arc<HashMap<String, LibSymbol>>);

impl LibSymbolTable {
    /// True when both tables are the same allocation (a copy that has not
    /// been mutated since).
    pub fn shares_storage_with(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }
}

impl std::ops::Deref for LibSymbolTable {
    type Target = HashMap<String, LibSymbol>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for LibSymbolTable {
    fn deref_mut(&mut self) -> &mut Self::Target {
        std::sync::Arc::make_mut(&mut self.0)
    }
}

impl FromIterator<(String, LibSymbol)> for LibSymbolTable {
    fn from_iter<I: IntoIterator<Item = (String, LibSymbol)>>(iter: I) -> Self {
        Self(std::sync::Arc::new(iter.into_iter().collect()))
    }
}

// ---------------------------------------------------------------------------
// Top-level sheet
// ---------------------------------------------------------------------------

/// `skip_serializing_if` predicate: a lock is written only when set, so an
/// untouched file re-saves byte-identical.
fn is_false(value: &bool) -> bool {
    !*value
}

/// Whether a drawing paints under the circuit or over it (#1583).
///
/// Drawings are documentation, so the default keeps them behind symbols,
/// wires and pins; `Above` is for a highlight or a callout laid over the
/// circuit. Text notes are not drawings and always stay on top.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DrawingPlacement {
    #[default]
    Behind,
    Above,
}

impl SchematicSheet {
    /// The placement of drawing `uuid`; [`DrawingPlacement::Behind`] when none
    /// was chosen.
    pub fn drawing_placement(&self, uuid: Uuid) -> DrawingPlacement {
        self.drawing_placements
            .get(&uuid)
            .copied()
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchematicSheet {
    pub uuid: Uuid,
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub generator: String,
    #[serde(default)]
    pub generator_version: String,
    #[serde(default)]
    pub paper_size: String,
    /// Sheet-wide default font family for every text item that names none.
    /// `None` means the bundled default (Iosevka). Stored under
    /// `[extras.sheet]` only when set, so legacy files stay byte-identical.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    /// The Typst release the sheet's rich notes were written for (#3029):
    /// set when a note is made rich, its source edited or Re-render chosen.
    /// `None` for a sheet that never recorded one. Stored as
    /// `typst_version` in `[extras.sheet]` only while a note is rich.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typst_release: Option<String>,
    #[serde(default = "default_root_sheet_page")]
    pub root_sheet_page: String,
    /// The grid (mm, above zero) an agent or CLI placement on this sheet
    /// snaps to (#2874); the person's view grid is their own. Saved as
    /// `grid_mm` in the `.snxsch` header only when not
    /// [`DEFAULT_SHEET_GRID_MM`].
    #[serde(
        default = "default_sheet_grid_mm",
        skip_serializing_if = "is_default_sheet_grid"
    )]
    pub grid_mm: f64,
    #[serde(default)]
    pub symbols: Vec<Symbol>,
    #[serde(default)]
    pub wires: Vec<Wire>,
    #[serde(default)]
    pub junctions: Vec<Junction>,
    #[serde(default)]
    pub labels: Vec<Label>,
    #[serde(default)]
    pub child_sheets: Vec<ChildSheet>,
    #[serde(default)]
    pub no_connects: Vec<NoConnect>,
    #[serde(default)]
    pub text_notes: Vec<TextNote>,
    #[serde(default)]
    pub buses: Vec<Bus>,
    #[serde(default)]
    pub bus_entries: Vec<BusEntry>,
    #[serde(default)]
    pub drawings: Vec<SchDrawing>,
    #[serde(default)]
    pub no_erc_directives: Vec<NoErcDirective>,
    /// Blankets, Compile Masks and Differential Pair directives (#2420).
    #[serde(default)]
    pub directives: Vec<super::SchDirective>,
    /// Harness connectors, harness wires and harness-typed sheet entries
    /// (#1280). Saved in `[extras.sheet]` only when not empty.
    #[serde(default, skip_serializing_if = "super::SheetHarness::is_empty")]
    pub harness: super::SheetHarness,
    /// Unions of sheet objects (mockup row 158). Saved in `[extras.sheet]` only when
    /// not empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unions: Vec<super::SchUnion>,
    #[serde(default)]
    pub title_block: HashMap<String, String>,
    /// Sheet variables (#1987): name to source text, shadowing the project
    /// variables of the same name (`crate::variables`). Saved in
    /// `[extras.sheet.variables]` only when not empty.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variables: BTreeMap<String, String>,
    #[serde(default)]
    pub lib_symbols: LibSymbolTable,
    /// Measured text widths for hit boxes; derived data, not saved.
    #[serde(skip)]
    pub text_widths: super::TextWidths,
    /// Widths measured on the author's machine, read from the file. Never
    /// changed by edits; refreshed only on the copy being saved (#2029).
    #[serde(skip)]
    pub text_extents: super::TextExtents,
    /// Net colour overrides set with the Active Bar net-colour pen, keyed by
    /// the uuid of the wire or junction they colour. Saved per sheet in
    /// `[extras.sheet.net_colors]`; empty (and not written) when the sheet
    /// has none. Overrides whose element no longer exists are pruned when
    /// the sheet is saved.
    #[serde(default)]
    pub net_colors: HashMap<Uuid, crate::theme::Color>,
    /// Name/value parameters of the sheet's nets, by net name (#3482). A list
    /// is never empty; an entry whose net is gone stays until it is removed.
    /// Saved in `[extras.sheet.net_parameters]` under `snxsch/1.11`, and only
    /// while one exists.
    #[serde(default)]
    pub net_parameters: BTreeMap<String, Vec<super::NetParameter>>,
    /// Where each drawing sits against the circuit (#1583), by drawing uuid.
    /// Only drawings that sit [`DrawingPlacement::Above`] have an entry: no
    /// entry means [`DrawingPlacement::Behind`], so a sheet that never chose
    /// one writes nothing and re-saves byte-identical. Saved in
    /// `[extras.sheet.drawing_placements]`.
    #[serde(default)]
    pub drawing_placements: BTreeMap<Uuid, DrawingPlacement>,
    /// Border, title block and zone counts of the sheet frame. Saved in
    /// `[extras.sheet.frame]` only when not the default.
    #[serde(default, skip_serializing_if = "SheetFrameSettings::is_default")]
    pub frame: SheetFrameSettings,
    /// Paper colour and coordinate origin (#2034). Saved in
    /// `[extras.sheet.page]` only when not the default.
    #[serde(default, skip_serializing_if = "super::SheetPageSettings::is_default")]
    pub page: super::SheetPageSettings,
    /// Id of the frame template the sheet was laid out from (#3510); `None`
    /// when none was chosen. Saved as `template` in `[extras.sheet.page]`
    /// only when set. An id whose template is missing is kept as written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_template: Option<String>,
    /// Keys in the `.snxsch` manifest and `[extras.sheet]` that this
    /// build does not recognise, kept per section so a save re-emits
    /// each where it was found. Empty for every file written by this
    /// build.
    #[serde(default, skip_serializing_if = "SheetUnknown::is_empty")]
    pub unknown: SheetUnknown,
}

fn default_root_sheet_page() -> String {
    "1".to_string()
}

fn default_sheet_grid_mm() -> f64 {
    DEFAULT_SHEET_GRID_MM
}

/// `skip_serializing_if` predicate: the default grid is not written.
fn is_default_sheet_grid(grid_mm: &f64) -> bool {
    *grid_mm == DEFAULT_SHEET_GRID_MM
}

/// An empty sheet with a nil uuid; every other field equals its serde default
/// (pinned by `sheet_default_equals_deserialized_empty_manifest`).
/// For fixtures and partial literals; production code builds sheets
/// exhaustively and mints real uuids.
impl Default for SchematicSheet {
    fn default() -> Self {
        Self {
            uuid: Uuid::nil(),
            version: 0,
            generator: String::new(),
            generator_version: String::new(),
            paper_size: String::new(),
            font_family: None,
            typst_release: None,
            root_sheet_page: default_root_sheet_page(),
            grid_mm: DEFAULT_SHEET_GRID_MM,
            symbols: Vec::new(),
            wires: Vec::new(),
            junctions: Vec::new(),
            labels: Vec::new(),
            child_sheets: Vec::new(),
            no_connects: Vec::new(),
            text_notes: Vec::new(),
            buses: Vec::new(),
            bus_entries: Vec::new(),
            drawings: Vec::new(),
            no_erc_directives: Vec::new(),
            directives: Vec::new(),
            harness: Default::default(),
            unions: Vec::new(),
            title_block: HashMap::new(),
            variables: BTreeMap::new(),
            lib_symbols: LibSymbolTable::default(),
            text_widths: super::TextWidths::default(),
            text_extents: super::TextExtents::default(),
            net_colors: HashMap::new(),
            net_parameters: BTreeMap::new(),
            drawing_placements: BTreeMap::new(),
            frame: SheetFrameSettings::default(),
            page: Default::default(),
            page_template: None,
            unknown: SheetUnknown::default(),
        }
    }
}

/// Zero-length wire at the origin with a nil uuid. For fixtures and partial
/// literals; production code builds wires exhaustively and mints real uuids.
impl Default for Wire {
    fn default() -> Self {
        Self {
            uuid: Uuid::nil(),
            start: Point::default(),
            end: Point::default(),
            stroke_width: 0.0,
            color: None,
            locked: false,
            unknown_columns: UnknownColumns::default(),
        }
    }
}

/// Junction at the origin with a nil uuid. For fixtures and partial literals;
/// production code builds junctions exhaustively and mints real uuids.
impl Default for Junction {
    fn default() -> Self {
        Self {
            uuid: Uuid::nil(),
            position: Point::default(),
            diameter: 0.0,
            minted: false,
            unknown: UnknownFields::default(),
            unknown_columns: UnknownColumns::default(),
        }
    }
}

// ---------------------------------------------------------------------------
// Selection -- identifies what the user has selected on the canvas
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SelectedKind {
    Symbol,
    Wire,
    Bus,
    BusEntry,
    Junction,
    NoConnect,
    /// Generic No-ERC directive (`SchematicSheet::no_erc_directives`).
    NoErcDirective,
    Label,
    /// Hierarchical sheet pin rendered on a child-sheet symbol.
    SheetPin,
    TextNote,
    ChildSheet,
    Drawing,
    /// A Blanket, Compile Mask or Differential Pair directive (#2420).
    Directive,
    /// Symbol reference field ("C39", "R1", …). UUID = symbol UUID.
    SymbolRefField,
    /// Symbol value field ("100n", "10k", …). UUID = symbol UUID.
    SymbolValField,
    /// A part parameter's own text (#4070). UUID = the text's own id
    /// (`SymbolFieldText::uuid`), not the part's; see `field_text_by_id`.
    SymbolParamField,
    /// A signal harness connector (#1280, `SheetHarness::connectors`).
    HarnessConnector,
    /// One entry of a harness connector. UUID = the entry's uuid.
    HarnessEntry,
    /// A harness wire segment (`SheetHarness::wires`).
    HarnessWire,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SelectedItem {
    pub uuid: Uuid,
    pub kind: SelectedKind,
}

impl SelectedItem {
    pub fn new(uuid: Uuid, kind: SelectedKind) -> Self {
        Self { uuid, kind }
    }
}

// ---------------------------------------------------------------------------
// Bounding box helpers
// ---------------------------------------------------------------------------

/// Axis-aligned bounding box in world (mm) coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

impl Aabb {
    pub fn new(x1: f64, y1: f64, x2: f64, y2: f64) -> Self {
        Self {
            min_x: x1.min(x2),
            min_y: y1.min(y2),
            max_x: x1.max(x2),
            max_y: y1.max(y2),
        }
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.min_x && x <= self.max_x && y >= self.min_y && y <= self.max_y
    }

    pub fn expand(&self, margin: f64) -> Self {
        Self {
            min_x: self.min_x - margin,
            min_y: self.min_y - margin,
            max_x: self.max_x + margin,
            max_y: self.max_y + margin,
        }
    }

    pub fn union(&self, other: &Aabb) -> Self {
        Self {
            min_x: self.min_x.min(other.min_x),
            min_y: self.min_y.min(other.min_y),
            max_x: self.max_x.max(other.max_x),
            max_y: self.max_y.max(other.max_y),
        }
    }

    /// Whether the two boxes share any point; boxes that only touch count.
    pub fn intersects(&self, other: &Aabb) -> bool {
        !(self.max_x < other.min_x
            || self.min_x > other.max_x
            || self.max_y < other.min_y
            || self.min_y > other.max_y)
    }

    /// Whether the two boxes share area; boxes that only touch do not count.
    pub fn overlaps_interior(&self, other: &Aabb) -> bool {
        self.min_x < other.max_x
            && self.max_x > other.min_x
            && self.min_y < other.max_y
            && self.max_y > other.min_y
    }

    pub fn width(&self) -> f64 {
        self.max_x - self.min_x
    }

    pub fn height(&self) -> f64 {
        self.max_y - self.min_y
    }
}

impl SchematicSheet {
    /// A point on `item` to anchor on: the position of a placed item, the
    /// midpoint of a wire or bus. `None` when the sheet has no such item, or
    /// the kind has no single point.
    pub fn item_anchor(&self, item: &SelectedItem) -> Option<Point> {
        let id = item.uuid;
        let midpoint = |a: Point, b: Point| Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        match item.kind {
            SelectedKind::Symbol => self
                .symbols
                .iter()
                .find(|s| s.uuid == id)
                .map(|s| s.position),
            SelectedKind::Label => self
                .labels
                .iter()
                .find(|l| l.uuid == id)
                .map(|l| l.position),
            SelectedKind::Junction => self
                .junctions
                .iter()
                .find(|j| j.uuid == id)
                .map(|j| j.position),
            SelectedKind::NoConnect => self
                .no_connects
                .iter()
                .find(|n| n.uuid == id)
                .map(|n| n.position),
            SelectedKind::NoErcDirective => self
                .no_erc_directives
                .iter()
                .find(|d| d.uuid == id)
                .map(|d| d.position),
            SelectedKind::Directive => self
                .directives
                .iter()
                .find(|d| d.uuid() == id)
                .map(super::SchDirective::anchor),
            SelectedKind::TextNote => self
                .text_notes
                .iter()
                .find(|t| t.uuid == id)
                .map(|t| t.position),
            SelectedKind::SheetPin => self
                .child_sheets
                .iter()
                .find_map(|cs| cs.pins.iter().find(|p| p.uuid == id))
                .map(|p| p.position),
            SelectedKind::Wire => self
                .wires
                .iter()
                .find(|w| w.uuid == id)
                .map(|w| midpoint(w.start, w.end)),
            SelectedKind::Bus => self
                .buses
                .iter()
                .find(|b| b.uuid == id)
                .map(|b| midpoint(b.start, b.end)),
            _ => None,
        }
    }

    /// True when the sheet was written by a newer Signex than this build.
    /// It loads for viewing but must not be edited or saved: the writer would
    /// drop content this build has no field for. The one rule every edit,
    /// save and bulk pass asks. A `snxsch/1.6` sheet still waiting for its
    /// project's library symbol bodies (#2212) is read-only too: its parts
    /// have no pins until the table is read. So is a library device sheet
    /// opened from a device sheet symbol (#3511).
    pub fn is_read_only(&self) -> bool {
        self.unknown.newer_minor_source.is_some()
            || self.unknown.bodies_pending
            || self.unknown.library_device.is_some()
    }

    /// Take what loading repaired in this sheet (see
    /// [`SheetLoadRepair`](crate::format::SheetLoadRepair)), leaving none behind: the
    /// opener reports it once, and undo snapshots and later reads never carry it.
    pub fn take_load_repairs(&mut self) -> Vec<crate::format::SheetLoadRepair> {
        std::mem::take(&mut self.unknown.load_repairs)
    }

    /// Take the fingerprint of the file bytes this copy was read from, so
    /// undo snapshots never carry it (#2760).
    pub fn take_source_hash(&mut self) -> Option<[u8; 32]> {
        self.unknown.source_hash.take().map(|hash| *hash)
    }

    /// The typed paper size and orientation stored in `paper_size`.
    pub fn sheet_size(&self) -> (super::SheetSize, super::SheetOrientation) {
        super::SheetSize::parse(&self.paper_size)
    }

    /// Page `(width_mm, height_mm)` of this sheet; the single reading the
    /// canvas frame and the PDF page share.
    pub fn paper_mm(&self) -> (f64, f64) {
        let (size, orientation) = self.sheet_size();
        size.dimensions_mm(orientation)
    }

    /// Compute the bounding box of all elements in the sheet.
    pub fn content_bounds(&self) -> Option<Aabb> {
        let mut aabb: Option<Aabb> = None;

        let mut extend = |x: f64, y: f64| {
            aabb = Some(match aabb {
                Some(a) => Aabb {
                    min_x: a.min_x.min(x),
                    min_y: a.min_y.min(y),
                    max_x: a.max_x.max(x),
                    max_y: a.max_y.max(y),
                },
                None => Aabb::new(x, y, x, y),
            });
        };

        for s in &self.symbols {
            extend(s.position.x, s.position.y);
        }
        for w in &self.wires {
            extend(w.start.x, w.start.y);
            extend(w.end.x, w.end.y);
        }
        for b in &self.buses {
            extend(b.start.x, b.start.y);
            extend(b.end.x, b.end.y);
        }
        for j in &self.junctions {
            extend(j.position.x, j.position.y);
        }
        for l in &self.labels {
            extend(l.position.x, l.position.y);
        }
        for n in &self.no_connects {
            extend(n.position.x, n.position.y);
        }
        for d in &self.no_erc_directives {
            extend(d.position.x, d.position.y);
        }
        for t in &self.text_notes {
            extend(t.position.x, t.position.y);
        }
        for c in &self.child_sheets {
            extend(c.position.x, c.position.y);
            extend(c.position.x + c.size.0, c.position.y + c.size.1);
        }

        // Add margin around content
        aabb.map(|a| a.expand(10.0))
    }
}

/// Distance from a point to a line segment.
pub fn point_to_segment_dist(px: f64, py: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let dx = bx - ax;
    let dy = by - ay;
    let len_sq = dx * dx + dy * dy;
    if len_sq < 1e-12 {
        return ((px - ax).powi(2) + (py - ay).powi(2)).sqrt();
    }
    let t = ((px - ax) * dx + (py - ay) * dy) / len_sq;
    let t = t.clamp(0.0, 1.0);
    let proj_x = ax + t * dx;
    let proj_y = ay + t * dy;
    ((px - proj_x).powi(2) + (py - proj_y).powi(2)).sqrt()
}

#[cfg(test)]
mod lib_symbol_table_tests {
    use super::*;

    fn symbol(id: &str) -> LibSymbol {
        LibSymbol {
            id: id.to_string(),
            reference: "U".into(),
            value: String::new(),
            footprint: String::new(),
            datasheet: String::new(),
            description: "d".into(),
            keywords: String::new(),
            fp_filters: String::new(),
            in_bom: true,
            on_board: true,
            in_pos_files: true,
            duplicate_pin_numbers_are_jumpers: false,
            graphics: Vec::new(),
            pins: Vec::new(),
            show_pin_numbers: true,
            show_pin_names: true,
            pin_name_offset: 0.0,
        }
    }

    #[test]
    fn serialises_byte_identically_to_the_plain_map() {
        let mut plain = HashMap::new();
        plain.insert("A:B".to_string(), symbol("A:B"));
        let table: LibSymbolTable = plain.clone().into_iter().collect();

        let from_table = serde_json::to_string(&table).unwrap();
        assert_eq!(from_table, serde_json::to_string(&plain).unwrap());

        let back: LibSymbolTable = serde_json::from_str(&from_table).unwrap();
        assert_eq!(serde_json::to_string(&back).unwrap(), from_table);
    }

    #[test]
    fn a_copy_shares_until_mutated_and_the_original_is_untouched() {
        let mut live: LibSymbolTable = [("A:B".to_string(), symbol("A:B"))].into_iter().collect();
        let snapshot = live.clone();
        assert!(live.shares_storage_with(&snapshot));

        live.insert("C:D".to_string(), symbol("C:D"));
        assert!(!live.shares_storage_with(&snapshot));
        assert_eq!(snapshot.len(), 1);
        assert_eq!(live.len(), 2);
    }
}

#[cfg(test)]
mod label_aabb_tests {
    use super::*;

    #[test]
    fn label_new_has_the_stock_look() {
        let label = Label::new("VCC", Point::new(1.0, 2.0), LabelType::Global);
        assert_eq!(label.text, "VCC");
        assert_eq!(label.position, Point::new(1.0, 2.0));
        assert_eq!(label.label_type, LabelType::Global);
        assert_eq!(label.rotation, 0.0);
        assert!(label.shape.is_empty());
        assert_eq!(label.font_size, SCHEMATIC_TEXT_MM);
        assert_eq!(label.font_family, None);
        assert_eq!(label.justify, HAlign::Left);
        assert_eq!(label.justify_v, VAlign::Bottom);
        assert!(!label.locked);
        assert!(label.unknown_columns.is_empty());
    }

    #[test]
    fn touching_boxes_intersect_but_share_no_interior() {
        let a = Aabb::new(0.0, 0.0, 1.0, 1.0);
        let touching = Aabb::new(1.0, 0.0, 2.0, 1.0);
        let apart = Aabb::new(1.5, 0.0, 2.5, 1.0);
        let over = Aabb::new(0.5, 0.5, 1.5, 1.5);
        assert!(a.intersects(&touching) && !a.overlaps_interior(&touching));
        assert!(!a.intersects(&apart) && !a.overlaps_interior(&apart));
        assert!(a.intersects(&over) && a.overlaps_interior(&over));
    }
}
