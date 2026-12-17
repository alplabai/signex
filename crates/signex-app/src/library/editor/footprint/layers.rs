//! Footprint editor layer registry — the seven Altium-spec layers a
//! footprint surfaces: F.Cu / B.Cu / F.SilkS / B.SilkS / F.Fab / B.Fab
//! / Edge.Cuts (the courtyard polygon stays on Edge.Cuts in this Phase
//! 2 cut; F.CrtYd / B.CrtYd land alongside the proper paste/mask
//! toggles in v0.9.x).

use iced::Color;
use signex_types::pcb_layer::{CopperLayer, PcbLayer, TechnicalLayer};

/// One of the visible layers shown in the Footprint tab toolbar.
///
/// The Standard/Altium layer model is much wider than this — F/B
/// paste, mask, adhesive, etc. all exist — but the MVP exposes only
/// the layers the user must see to draw a pad + courtyard. Extending
/// this enum is purely additive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FpLayer {
    FCu,
    BCu,
    FSilks,
    BSilks,
    FFab,
    BFab,
    /// Edge.Cuts — board outline. The courtyard polygon also draws
    /// here in the MVP because we don't yet have a separate
    /// `F.CrtYd` toggle.
    EdgeCuts,
}

impl FpLayer {
    /// Display order — left to right along the layer toolbar.
    pub const ORDER: &'static [FpLayer] = &[
        FpLayer::FCu,
        FpLayer::BCu,
        FpLayer::FSilks,
        FpLayer::BSilks,
        FpLayer::FFab,
        FpLayer::BFab,
        FpLayer::EdgeCuts,
    ];

    /// Short display label for the toolbar pill — Altium nomenclature
    /// per `docs/UX_REFERENCE_ALTIUM.md`. The Standard/data-layer name is
    /// available via [`Self::standard_name`] for sexpr round-trips.
    pub fn label(self) -> &'static str {
        match self {
            FpLayer::FCu => "Top Layer",
            FpLayer::BCu => "Bottom Layer",
            FpLayer::FSilks => "Top Silkscreen",
            FpLayer::BSilks => "Bottom Silkscreen",
            FpLayer::FFab => "Top Assembly",
            FpLayer::BFab => "Bottom Assembly",
            FpLayer::EdgeCuts => "Keep-Out",
        }
    }

    /// The catalog message of [`Self::label`].
    pub fn message(self) -> signex_i18n::MessageId {
        use signex_i18n::ids;
        match self {
            FpLayer::FCu => ids::EDITORS_LAYER_TOP,
            FpLayer::BCu => ids::EDITORS_LAYER_BOTTOM,
            FpLayer::FSilks => ids::EDITORS_LAYER_TOP_OVERLAY,
            FpLayer::BSilks => ids::EDITORS_LAYER_BOTTOM_OVERLAY,
            FpLayer::FFab => ids::EDITORS_LAYER_TOP_ASSEMBLY,
            FpLayer::BFab => ids::EDITORS_LAYER_BOTTOM_ASSEMBLY,
            FpLayer::EdgeCuts => ids::EDITORS_LAYER_KEEP_OUT,
        }
    }

    /// Standard layer-name string used in `.standard_mod` / footprint S-expressions.
    pub fn standard_name(self) -> &'static str {
        match self {
            FpLayer::FCu => "F.Cu",
            FpLayer::BCu => "B.Cu",
            FpLayer::FSilks => "F.SilkS",
            FpLayer::BSilks => "B.SilkS",
            FpLayer::FFab => "F.Fab",
            FpLayer::BFab => "B.Fab",
            FpLayer::EdgeCuts => "Edge.Cuts",
        }
    }

    /// Convert a Standard layer-name string into our enum, returning
    /// `None` for any layer the MVP doesn't expose. Used when parsing
    /// a footprint sexpr — graphics on unknown layers are still drawn
    /// (they end up routed to a sensible default colour) but the
    /// toolbar can't toggle them.
    pub fn from_standard_name(name: &str) -> Option<FpLayer> {
        match name {
            "F.Cu" => Some(FpLayer::FCu),
            "B.Cu" => Some(FpLayer::BCu),
            "F.SilkS" => Some(FpLayer::FSilks),
            "B.SilkS" => Some(FpLayer::BSilks),
            "F.Fab" => Some(FpLayer::FFab),
            "B.Fab" => Some(FpLayer::BFab),
            "Edge.Cuts" => Some(FpLayer::EdgeCuts),
            _ => None,
        }
    }

    /// The layer's colour: the colour of its board layer in the one board
    /// palette, so a footprint looks the same in the editor, the previews
    /// and on the board in every theme (#2375).
    pub fn color(self) -> Color {
        crate::pcb_canvas::layer_style::board_layer_colour(self.board_layer())
    }
}

/// The colour of a footprint graphic on another board layer (#3133): its
/// board layer's colour, as on the board. A layer id this build does not
/// know draws in the Notes colour, so the graphic still shows.
pub fn layer_graphic_colour(
    graphic: &signex_library::primitive::footprint::FpLayerGraphic,
) -> Color {
    let layer = graphic
        .board_layer()
        .unwrap_or(PcbLayer::Technical(TechnicalLayer::Notes));
    crate::pcb_canvas::layer_style::board_layer_colour(layer)
}

/// The Layers panel group of a graphic on another board layer (#3133): the
/// side of its board layer; a board-wide or unknown layer is Board.
pub fn layer_graphic_side(
    graphic: &signex_library::primitive::footprint::FpLayerGraphic,
) -> FpSide {
    match graphic.board_layer().and_then(PcbLayer::side) {
        Some(signex_types::pcb_layer::BoardSide::Top) => FpSide::Top,
        Some(signex_types::pcb_layer::BoardSide::Bottom) => FpSide::Bottom,
        None => FpSide::Board,
    }
}

/// A Layers panel row for the graphics of a footprint on one other board
/// layer (#3133).
#[derive(Debug, Clone, PartialEq)]
pub struct OtherLayerRow {
    /// The board layer id the graphics carry; the eye sends it.
    pub id: String,
    /// The layer the id names; `None` for one this build does not know.
    pub layer: Option<PcbLayer>,
    pub side: FpSide,
    pub colour: Color,
    pub visible: bool,
}

/// The rows of the board layers `fp`'s graphics on other layers use, each
/// once, in board layer order (unknown ids last, by name); `hidden` lists
/// the ids the panel hides.
pub fn other_layer_rows(
    fp: &signex_library::primitive::Footprint,
    hidden: &[String],
) -> Vec<OtherLayerRow> {
    let mut rows: Vec<OtherLayerRow> = Vec::new();
    for g in &fp.layer_graphics {
        if rows.iter().any(|r| r.id == g.layer.as_str()) {
            continue;
        }
        rows.push(OtherLayerRow {
            id: g.layer.0.clone(),
            layer: g.board_layer(),
            side: layer_graphic_side(g),
            colour: layer_graphic_colour(g),
            visible: !hidden.iter().any(|h| h == g.layer.as_str()),
        });
    }
    rows.sort_by_key(row_order);
    rows
}

/// Board layer order, unknown ids last by name.
fn row_order(row: &OtherLayerRow) -> (usize, String) {
    let at = row.layer.and_then(|l| PcbLayer::all().position(|p| p == l));
    (at.unwrap_or(usize::MAX), row.id.clone())
}

/// The layers the Layers panel always offers as draw layers, whether or not
/// a graphic is on them yet (#3205): Mechanical 1 to 4 and Notes. The fixed
/// Top and Bottom Assembly rows already cover the assembly drawings. A layer
/// drawn on is listed as soon as it holds a graphic.
fn starter_draw_layers() -> impl Iterator<Item = PcbLayer> {
    let mechanical = (1..=4)
        .filter_map(signex_types::pcb_layer::MechanicalLayer::new)
        .map(PcbLayer::Mechanical);
    [PcbLayer::Technical(TechnicalLayer::Notes)]
        .into_iter()
        .chain(mechanical)
}

/// The panel's rows for layers outside the seven fixed ones: those
/// [`other_layer_rows`] lists, then the starter draw layers and the current
/// draw layer when they hold nothing yet, in board layer order (#3205).
pub fn panel_layer_rows(
    fp: &signex_library::primitive::Footprint,
    hidden: &[String],
    draw_layer: PcbLayer,
) -> Vec<OtherLayerRow> {
    let mut rows = other_layer_rows(fp, hidden);
    for layer in starter_draw_layers().chain([draw_layer]) {
        let id = signex_types::format::pcb_layer_token(layer);
        let fixed = FpLayer::ORDER.iter().any(|l| l.board_layer() == layer);
        if layer.is_copper() || fixed || rows.iter().any(|r| r.id == id) {
            continue;
        }
        rows.push(OtherLayerRow {
            id,
            layer: Some(layer),
            side: match layer.side() {
                Some(signex_types::pcb_layer::BoardSide::Top) => FpSide::Top,
                Some(signex_types::pcb_layer::BoardSide::Bottom) => FpSide::Bottom,
                None => FpSide::Board,
            },
            colour: crate::pcb_canvas::layer_style::board_layer_colour(layer),
            visible: true,
        });
    }
    rows.sort_by_key(row_order);
    rows
}

/// The name the editor shows for a draw layer: the footprint editor's own
/// name for one of its seven fixed layers, else the board's name (#3205).
pub fn draw_layer_name(i18n: &signex_i18n::I18n, layer: PcbLayer) -> signex_i18n::Localized {
    match FpLayer::ORDER.iter().find(|l| l.board_layer() == layer) {
        Some(fixed) => i18n.message(fixed.message(), &[]),
        None => crate::pcb_canvas::layer_style::role_layer_name(i18n, layer),
    }
}

/// How the footprint canvases draw the layers. The colours always come
/// from the board palette ([`FpLayer::color`]); the variant only picks the
/// drawing style around them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LayerPalette {
    /// The footprint editor: dashed courtyard, slightly see-through pads.
    #[default]
    Editor,
    /// Read-only previews: solid courtyard and opaque pads, as on the
    /// board (#2348).
    Board,
}

impl LayerPalette {
    /// Outline colour of a selected pad or silk graphic.
    pub fn selection_ink(self) -> Color {
        Color::WHITE
    }

    /// Whether the courtyard is drawn dashed (the editor canvas).
    pub fn dashes_courtyard(self) -> bool {
        self == LayerPalette::Editor
    }

    /// Colour of the courtyard outline: Courtyard Top, where the board
    /// puts it.
    pub fn courtyard_colour(self) -> Color {
        crate::pcb_canvas::layer_style::board_layer_colour(PcbLayer::Technical(
            TechnicalLayer::CourtyardTop,
        ))
    }

    /// Alpha of a pad's copper fill: opaque as on the board, slightly
    /// see-through in the editor.
    pub fn pad_fill_alpha(self) -> f32 {
        if self == LayerPalette::Board {
            1.0
        } else {
            0.85
        }
    }

    /// Edge stroke of a pad filled with `fill`: the fill colour itself.
    pub fn pad_edge(self, fill: Color) -> Color {
        Color { a: 1.0, ..fill }
    }
}

/// The board side a layer sits on; drives the grouping of the layers panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FpSide {
    Top,
    Bottom,
    Board,
}

impl FpSide {
    /// Display order of the groups in the layers panel.
    pub const ORDER: &'static [FpSide] = &[FpSide::Top, FpSide::Bottom, FpSide::Board];

    /// The group heading of the layers panel, written in capitals.
    pub fn heading(self) -> signex_i18n::MessageId {
        use signex_i18n::ids;
        match self {
            FpSide::Top => ids::EDITORS_LAYERS_SIDE_TOP,
            FpSide::Bottom => ids::EDITORS_LAYERS_SIDE_BOTTOM,
            FpSide::Board => ids::EDITORS_LAYERS_SIDE_BOARD,
        }
    }
}

impl FpLayer {
    /// The board layer this layer's graphics land on, as `signex-library`
    /// places a footprint (Edge.Cuts stays the board outline).
    pub fn board_layer(self) -> PcbLayer {
        use TechnicalLayer as T;
        match self {
            FpLayer::FCu => PcbLayer::Copper(CopperLayer::Top),
            FpLayer::BCu => PcbLayer::Copper(CopperLayer::Bottom),
            FpLayer::FSilks => PcbLayer::Technical(T::SilkscreenTop),
            FpLayer::BSilks => PcbLayer::Technical(T::SilkscreenBottom),
            FpLayer::FFab => PcbLayer::Technical(T::FabTop),
            FpLayer::BFab => PcbLayer::Technical(T::FabBottom),
            FpLayer::EdgeCuts => PcbLayer::Technical(T::EdgeCuts),
        }
    }

    /// The side of the board this layer belongs to.
    pub fn side(self) -> FpSide {
        match self {
            FpLayer::FCu | FpLayer::FSilks | FpLayer::FFab => FpSide::Top,
            FpLayer::BCu | FpLayer::BSilks | FpLayer::BFab => FpSide::Bottom,
            FpLayer::EdgeCuts => FpSide::Board,
        }
    }
}

/// Per-layer visibility map — a 7-entry struct we index by `FpLayer`
/// rather than a `HashMap` so the footprint state is `Clone +
/// PartialEq` without a derive dance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayerVisibility {
    pub f_cu: bool,
    pub b_cu: bool,
    pub f_silks: bool,
    pub b_silks: bool,
    pub f_fab: bool,
    pub b_fab: bool,
    pub edge_cuts: bool,
}

// Beside `FpLayer`, which names iced: `EditorPad` itself lives in the UI-free
// `crate::app::footprint_pad` (#3314).
impl crate::app::footprint_pad::EditorPad {
    /// Layer the pad lives on for hit-testing / toggle gating.
    pub fn primary_layer(&self) -> FpLayer {
        self.layers
            .first()
            .and_then(|name| FpLayer::from_standard_name(name.as_str()))
            .unwrap_or(FpLayer::FCu)
    }

    /// The side the pad reads as (#3994): Multi-Layer when its layers name
    /// both board sides, else the one side they name. Names go through the
    /// library's board-footprint table, so the editor's (`*.Cu`, `B.Mask`) and
    /// the stock library's (`Top Layer|Bottom Layer`) agree. The copper
    /// layers decide when any names a side, so `F.Cu` + `*.Mask` stays Top;
    /// the other layers decide only without them. Layers that name no side
    /// read the primary layer's side.
    pub fn pad_side(&self) -> crate::app::footprint_pad::PadSide {
        use crate::app::footprint_pad::PadSide;
        use signex_types::pcb_layer::BoardSide;
        let named: Vec<PcbLayer> = self
            .layers
            .iter()
            .flat_map(|name| signex_library::layer_token_board_layers(name.as_str()))
            .collect();
        let sides_of = |copper: bool| -> (bool, bool) {
            named
                .iter()
                .filter(|layer| layer.is_copper() == copper)
                .filter_map(|layer| layer.side())
                .fold((false, false), |(top, bottom), side| match side {
                    BoardSide::Top => (true, bottom),
                    BoardSide::Bottom => (top, true),
                })
        };
        let copper = sides_of(true);
        let sides = if copper == (false, false) {
            sides_of(false)
        } else {
            copper
        };
        match sides {
            (true, true) => PadSide::All,
            (true, false) => PadSide::Top,
            (false, true) => PadSide::Bottom,
            (false, false) => match self.primary_layer().side() {
                FpSide::Top => PadSide::Top,
                FpSide::Bottom => PadSide::Bottom,
                FpSide::Board => PadSide::All,
            },
        }
    }
}

impl Default for LayerVisibility {
    fn default() -> Self {
        // Front-side layers on by default. Back layers off so a freshly
        // opened SMD footprint doesn't render duplicated silk/fab over
        // the front view.
        Self {
            f_cu: true,
            b_cu: false,
            f_silks: true,
            b_silks: false,
            f_fab: true,
            b_fab: false,
            edge_cuts: true,
        }
    }
}

impl LayerVisibility {
    pub fn get(&self, layer: FpLayer) -> bool {
        match layer {
            FpLayer::FCu => self.f_cu,
            FpLayer::BCu => self.b_cu,
            FpLayer::FSilks => self.f_silks,
            FpLayer::BSilks => self.b_silks,
            FpLayer::FFab => self.f_fab,
            FpLayer::BFab => self.b_fab,
            FpLayer::EdgeCuts => self.edge_cuts,
        }
    }

    /// Every layer visible.
    pub fn show_all(&mut self) {
        *self = Self {
            f_cu: true,
            b_cu: true,
            f_silks: true,
            b_silks: true,
            f_fab: true,
            b_fab: true,
            edge_cuts: true,
        };
    }

    /// Top-side layers and the board outline visible, bottom side hidden.
    pub fn show_top_side_only(&mut self) {
        *self = Self {
            f_cu: true,
            b_cu: false,
            f_silks: true,
            b_silks: false,
            f_fab: true,
            b_fab: false,
            edge_cuts: true,
        };
    }

    pub fn toggle(&mut self, layer: FpLayer) {
        match layer {
            FpLayer::FCu => self.f_cu = !self.f_cu,
            FpLayer::BCu => self.b_cu = !self.b_cu,
            FpLayer::FSilks => self.f_silks = !self.f_silks,
            FpLayer::BSilks => self.b_silks = !self.b_silks,
            FpLayer::FFab => self.f_fab = !self.f_fab,
            FpLayer::BFab => self.b_fab = !self.b_fab,
            FpLayer::EdgeCuts => self.edge_cuts = !self.edge_cuts,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pcb_canvas::layer_style::layer_colour;
    use signex_types::theme::{ThemeId, theme_tokens};

    /// The footprint editor draws each layer in the colour the PCB canvas
    /// gives its board layer, in both themes (#2375, #2468).
    #[test]
    fn editor_layer_colours_equal_the_pcb_canvas_colours() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = theme_tokens(id);
            for layer in FpLayer::ORDER {
                assert_eq!(
                    layer.color(),
                    layer_colour(layer.board_layer(), &tokens),
                    "{layer:?} in {id:?}"
                );
            }
        }
    }

    /// Top copper is the board's red, not the gold of the old editor set.
    #[test]
    fn editor_top_copper_is_the_board_red() {
        let gold = Color::from_rgb8(0xD8, 0xB4, 0x6A);
        assert_ne!(FpLayer::FCu.color(), gold);
        assert_eq!(
            FpLayer::FCu.color(),
            Color::from_rgb8(0xD0, 0x40, 0x40),
            "the board palette's top copper"
        );
    }

    fn side_of(names: &[&str]) -> crate::app::footprint_pad::PadSide {
        let mut pad = crate::app::footprint_pad::EditorPad::new_default("1".into(), (0.0, 0.0));
        pad.layers = names
            .iter()
            .map(|n| signex_library::LayerId::new(*n))
            .collect();
        pad.pad_side()
    }

    /// #3994 review: a top SMD pad whose mask or a technical layer names the
    /// bottom side stays Top; the copper layers decide the side, so the bake
    /// adds no bottom copper or paste.
    #[test]
    fn copper_decides_the_pad_side_over_technical_layers() {
        use crate::app::footprint_pad::PadSide;
        assert_eq!(side_of(&["F.Cu", "F.Paste", "*.Mask"]), PadSide::Top);
        assert_eq!(side_of(&["F.Cu", "B.Fab"]), PadSide::Top);
        assert_eq!(side_of(&["B.Cu", "*.Paste", "*.Mask"]), PadSide::Bottom);
        assert_eq!(
            side_of(&["Top Layer", "Top Paste", "Bottom Solder"]),
            PadSide::Top
        );
    }

    /// Both copper sides, or none named, still read as before: `*.Cu` is
    /// Multi-Layer, and a hole pad naming only both masks is Multi-Layer by
    /// its technical layers.
    #[test]
    fn pad_side_without_one_copper_side_reads_all_or_the_technical_layers() {
        use crate::app::footprint_pad::PadSide;
        assert_eq!(side_of(&["*.Cu"]), PadSide::All);
        assert_eq!(side_of(&["*.Cu", "F.Mask"]), PadSide::All);
        assert_eq!(side_of(&["F.Cu", "B.Cu", "F.Mask"]), PadSide::All);
        assert_eq!(side_of(&["Multi-Layer"]), PadSide::All);
        assert_eq!(side_of(&["F.Mask", "B.Mask"]), PadSide::All);
        assert_eq!(side_of(&["B.Mask", "B.Paste"]), PadSide::Bottom);
        assert_eq!(side_of(&["In1.Cu", "B.Mask"]), PadSide::Bottom);
    }
}
