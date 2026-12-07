//! The names and colours the board view gives a board's layers (#2223).
//! Names are catalog messages, except a mechanical layer the user named;
//! colours come from the board palette (`styles::board_canvas_colors`).

use iced::Color;
use signex_gfx::style::ColorSlot;
use signex_i18n::{I18n, Localized, MessageId, ids, t};
use signex_renderer::pcb::{BoardPaint, LayerRow};
use signex_renderer::theme::ResolvedTheme;
use signex_types::format::pcb_layer_token;
use signex_types::pcb_copper_order::CopperOrder;
use signex_types::pcb_layer::{CopperLayer, PcbLayer, TechnicalLayer};
use signex_types::theme::ThemeTokens;
use signex_widgets::Label;

use crate::layer_strip_prefs::LayerNameStyle;

/// The name of `layer` on a board whose copper is `order` (#2569): copper
/// by its place in the stack, L1 the top, every other layer by its catalog
/// name.
pub fn layer_name(i18n: &I18n, order: &CopperOrder, layer: PcbLayer) -> Localized {
    match layer {
        PcbLayer::Copper(copper) => copper_name(i18n, order, copper),
        other => non_copper_name(i18n, other),
    }
}

/// The name of a board's copper layer by its place in `order` (#2569):
/// `L1 (Top)`, `L2`, ..., `Ln (Bottom)`. Plain text, so a search, a test or
/// a tab width reads one name.
pub fn copper_name(i18n: &I18n, order: &CopperOrder, layer: CopperLayer) -> Localized {
    numbered_copper_name(i18n, layer, order.number(layer))
}

/// [`copper_name`] of `layer` whose stack number, `number`, is known
/// already (a fabrication note carries it).
pub fn numbered_copper_name(i18n: &I18n, layer: CopperLayer, number: u32) -> Localized {
    let id = match layer {
        CopperLayer::Top => ids::PCB_LAYER_COPPER_TOP,
        CopperLayer::Bottom => ids::PCB_LAYER_COPPER_BOTTOM,
        CopperLayer::Inner(_) => ids::PCB_LAYER_COPPER_INNER,
    };
    i18n.name_plain(id, &[("number", number.into())])
}

/// The name of `layer` where there is no board stack, in a footprint: copper
/// by its role (Top Layer, Mid-Layer n, Bottom Layer).
pub fn role_layer_name(i18n: &I18n, layer: PcbLayer) -> Localized {
    match layer {
        PcbLayer::Copper(copper) => role_copper_name(i18n, copper),
        other => non_copper_name(i18n, other),
    }
}

/// The role name of a footprint's copper layer.
pub fn role_copper_name(i18n: &I18n, layer: CopperLayer) -> Localized {
    match layer {
        CopperLayer::Top => t!(i18n, ids::PCB_LAYER_TOP_COPPER),
        CopperLayer::Bottom => t!(i18n, ids::PCB_LAYER_BOTTOM_COPPER),
        CopperLayer::Inner(n) => {
            t!(i18n, ids::PCB_LAYER_INNER_COPPER, "index" => u32::from(n.index()))
        }
    }
}

/// The catalog name of a technical or mechanical layer.
fn non_copper_name(i18n: &I18n, layer: PcbLayer) -> Localized {
    match layer {
        PcbLayer::Copper(copper) => role_copper_name(i18n, copper),
        PcbLayer::Technical(technical) => i18n.message(technical_id(technical), &[]),
        PcbLayer::Mechanical(m) => {
            t!(i18n, ids::PCB_LAYER_MECHANICAL, "index" => u32::from(m.index()))
        }
    }
}

/// The name of `layer` in `style` (#2394): copper is `L<n>` in the short and
/// medium names (#2569); a technical layer has no medium name and keeps its
/// long one.
pub fn styled_layer_name(
    i18n: &I18n,
    order: &CopperOrder,
    layer: PcbLayer,
    style: LayerNameStyle,
) -> Localized {
    match (style, layer) {
        (LayerNameStyle::Long, _) => layer_name(i18n, order, layer),
        (LayerNameStyle::Short | LayerNameStyle::Medium, PcbLayer::Copper(copper)) => {
            let number = order.number(copper);
            i18n.name_plain(ids::PCB_LAYER_COPPER_SHORT, &[("number", number.into())])
        }
        (LayerNameStyle::Short, PcbLayer::Mechanical(m)) => {
            t!(i18n, ids::PCB_LAYER_SHORT_MECHANICAL, "index" => u32::from(m.index()))
        }
        (LayerNameStyle::Short, _) => {
            t!(i18n, ids::PCB_LAYER_SHORT, "layer" => pcb_layer_token(layer))
        }
        (LayerNameStyle::Medium, PcbLayer::Mechanical(m)) => {
            t!(i18n, ids::PCB_LAYER_MEDIUM_MECHANICAL, "index" => u32::from(m.index()))
        }
        (LayerNameStyle::Medium, PcbLayer::Technical(_)) => layer_name(i18n, order, layer),
    }
}

/// The name a Layers panel row shows: the user's name for a mechanical
/// layer they named, else the board name.
pub fn row_label(i18n: &I18n, order: &CopperOrder, row: &LayerRow) -> Label<'static> {
    match &row.user_name {
        Some(name) => signex_i18n::UserText::new(name.clone()).into(),
        None => layer_name(i18n, order, row.layer).into(),
    }
}

fn technical_id(layer: TechnicalLayer) -> MessageId {
    use TechnicalLayer as T;
    match layer {
        T::EdgeCuts => ids::PCB_LAYER_BOARD_OUTLINE,
        T::Margin => ids::PCB_LAYER_MARGIN,
        T::SilkscreenTop => ids::PCB_LAYER_SILKSCREEN_TOP,
        T::SilkscreenBottom => ids::PCB_LAYER_SILKSCREEN_BOTTOM,
        T::SolderMaskTop => ids::PCB_LAYER_SOLDER_MASK_TOP,
        T::SolderMaskBottom => ids::PCB_LAYER_SOLDER_MASK_BOTTOM,
        T::PasteTop => ids::PCB_LAYER_PASTE_TOP,
        T::PasteBottom => ids::PCB_LAYER_PASTE_BOTTOM,
        T::AdhesiveTop => ids::PCB_LAYER_ADHESIVE_TOP,
        T::AdhesiveBottom => ids::PCB_LAYER_ADHESIVE_BOTTOM,
        T::FabTop => ids::PCB_LAYER_FAB_TOP,
        T::FabBottom => ids::PCB_LAYER_FAB_BOTTOM,
        T::AssemblyTop => ids::PCB_LAYER_ASSEMBLY_TOP,
        T::AssemblyBottom => ids::PCB_LAYER_ASSEMBLY_BOTTOM,
        T::CourtyardTop => ids::PCB_LAYER_COURTYARD_TOP,
        T::CourtyardBottom => ids::PCB_LAYER_COURTYARD_BOTTOM,
        T::Body3dTop => ids::PCB_LAYER_BODY_3D_TOP,
        T::Body3dBottom => ids::PCB_LAYER_BODY_3D_BOTTOM,
        T::KeepoutTop => ids::PCB_LAYER_KEEPOUT_TOP,
        T::KeepoutBottom => ids::PCB_LAYER_KEEPOUT_BOTTOM,
        T::FiducialTop => ids::PCB_LAYER_FIDUCIAL_TOP,
        T::FiducialBottom => ids::PCB_LAYER_FIDUCIAL_BOTTOM,
        T::DesignatorTop => ids::PCB_LAYER_DESIGNATOR_TOP,
        T::DesignatorBottom => ids::PCB_LAYER_DESIGNATOR_BOTTOM,
        T::Dimensions => ids::PCB_LAYER_DIMENSIONS,
        T::Notes => ids::PCB_LAYER_NOTES,
        T::DrillDrawing => ids::PCB_LAYER_DRILL_DRAWING,
        T::Eco1 => ids::PCB_LAYER_ECO_1,
        T::Eco2 => ids::PCB_LAYER_ECO_2,
    }
}

/// The colour `layer` is listed with. Board views use one palette in both
/// themes, so the chrome `tokens` do not change a swatch.
pub fn layer_colour(layer: PcbLayer, _tokens: &ThemeTokens) -> Color {
    board_layer_colour(layer)
}

/// The solder mask colour of the top and the bottom face, as the side views
/// draw them (#3635).
pub fn solder_mask_colours(tokens: &ThemeTokens) -> (Color, Color) {
    let colour = |t| layer_colour(PcbLayer::Technical(t), tokens);
    (
        colour(TechnicalLayer::SolderMaskTop),
        colour(TechnicalLayer::SolderMaskBottom),
    )
}

// The palette colour of a layer and of the Multi-Layer row: the board palette
// types' lookup, which is `signex_types::theme::BoardLayerPalette` (#2562).
pub use signex_widgets::board_palette::{board_layer_colour, multi_layer_colour};

/// The colour of `layer` in a board view: the colour the view gave it
/// (#2363), at the palette colour's alpha, else the palette's. The Layers
/// panel chip and the board text layer read it; the scene takes the same
/// override through `ResolvedTheme::with_paint`.
pub fn painted_layer_colour(paint: &BoardPaint, layer: PcbLayer) -> Color {
    let palette = board_layer_colour(layer);
    match paint.colour(layer) {
        Some([r, g, b]) => Color {
            a: palette.a,
            ..Color::from_rgb8(r, g, b)
        },
        None => palette,
    }
}

/// The colour the ratsnest (Connection Lines) is drawn in.
pub fn ratsnest_colour() -> Color {
    let [r, g, b, a] = ResolvedTheme::from_canvas_colors(crate::styles::board_canvas_colors())
        .color(ColorSlot::Ratsnest);
    Color { r, g, b, a }
}

/// The colour the board grid is drawn in.
pub fn grid_colour() -> Color {
    crate::render_config::to_iced(&crate::styles::board_canvas_colors().grid)
}

/// The colour the board origin marker is drawn in.
pub fn origin_marker_colour() -> Color {
    crate::render_config::to_iced(&crate::styles::board_canvas_colors().cursor)
}

/// How strongly a selected part is washed in the selection colour in 3D.
const BOARD_3D_HIGHLIGHT_ALPHA: f32 = 0.45;

/// Green solder mask, slightly translucent. The board stores no mask colour.
const BOARD_3D_MASK: [f32; 4] = [0.05, 0.32, 0.16, 0.88];
/// FR-4 laminate.
const BOARD_3D_SUBSTRATE: [f32; 4] = [0.63, 0.58, 0.40, 1.0];
/// Bare copper.
const BOARD_3D_COPPER: [f32; 4] = [0.80, 0.50, 0.27, 1.0];
/// Gold surface finish. The board stores no finish.
const BOARD_3D_FINISH: [f32; 4] = [0.90, 0.73, 0.33, 1.0];
/// White silkscreen ink.
const BOARD_3D_SILK: [f32; 4] = [0.95, 0.95, 0.92, 1.0];
/// A moulded part body with no colour of its own.
const BOARD_3D_BODY: [f32; 4] = [0.16, 0.16, 0.18, 1.0];

/// The physical materials of the board 3D view (#2390). They do not follow
/// the flat view's layer palette: see `docs/RENDERING_RULES.md`, "board-3d".
pub fn board_3d_colors() -> signex_renderer::board3d::Board3dColors {
    signex_renderer::board3d::Board3dColors {
        mask: BOARD_3D_MASK,
        substrate: BOARD_3D_SUBSTRATE,
        copper: BOARD_3D_COPPER,
        finish: BOARD_3D_FINISH,
        silk: BOARD_3D_SILK,
        body: BOARD_3D_BODY,
    }
}

/// The wash over a selected part in the board 3D view: the selection slot.
pub fn board_3d_highlight() -> [f32; 4] {
    let [r, g, b, _] = ResolvedTheme::from_canvas_colors(crate::styles::board_canvas_colors())
        .color(ColorSlot::Selection);
    [r, g, b, BOARD_3D_HIGHLIGHT_ALPHA]
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_renderer::pcb::{BOARD_OUTLINE, copper_slot};
    use signex_types::theme::{Color as ThemeColor, pair_bottom};

    /// The 3D board is drawn in materials: no flat-view layer colour.
    #[test]
    fn no_3d_material_is_a_flat_view_layer_colour() {
        let c = board_3d_colors();
        let materials = [c.mask, c.substrate, c.copper, c.finish, c.silk, c.body];
        for layer in PcbLayer::all() {
            let flat = board_layer_colour(layer);
            for material in materials {
                assert_ne!(
                    [material[0], material[1], material[2]],
                    [flat.r, flat.g, flat.b],
                    "{layer:?}"
                );
            }
        }
    }

    /// Every layer has a catalog name: none falls back to its message id.
    #[test]
    fn every_layer_has_a_catalog_name() {
        let i18n = I18n::en_us();
        let order = CopperOrder::default();
        for layer in PcbLayer::all() {
            let name = role_layer_name(&i18n, layer).into_string();
            assert!(!name.starts_with("pcb-layer-"), "{layer:?}: {name}");
            let name = layer_name(&i18n, &order, layer).into_string();
            assert!(!name.starts_with("pcb-layer-"), "{layer:?}: {name}");
        }
        assert_eq!(
            role_copper_name(&i18n, CopperLayer::Top).into_string(),
            "Top Layer"
        );
    }

    fn board_order(count: u8) -> CopperOrder {
        use signex_types::pcb_layer::InnerCopper;
        let inner = (1..count - 1)
            .filter_map(InnerCopper::new)
            .map(CopperLayer::Inner);
        CopperOrder::from_layers(
            std::iter::once(CopperLayer::Top)
                .chain(inner)
                .chain(std::iter::once(CopperLayer::Bottom)),
        )
    }

    /// #2569: a board's copper is named by stack place, L1 the top and Ln
    /// the bottom, for 2, 4 and 6 layers, in each tab name style.
    #[test]
    fn board_copper_is_named_l1_to_ln_by_stack_place() {
        let i18n = I18n::en_us();
        for count in [2u8, 4, 6] {
            let order = board_order(count);
            let names: Vec<String> = order
                .layers()
                .iter()
                .map(|&c| copper_name(&i18n, &order, c).into_string())
                .collect();
            let mut want = vec!["L1 (Top)".to_owned()];
            want.extend((2..count).map(|n| format!("L{n}")));
            want.push(format!("L{count} (Bottom)"));
            assert_eq!(names, want, "{count} layers");
            for (i, &c) in order.layers().iter().enumerate() {
                let short = format!("L{}", i + 1);
                for style in [LayerNameStyle::Short, LayerNameStyle::Medium] {
                    let name = styled_layer_name(&i18n, &order, PcbLayer::Copper(c), style);
                    assert_eq!(name.into_string(), short, "{count} layers, {style:?}");
                }
                let long = LayerNameStyle::Long;
                let long = styled_layer_name(&i18n, &order, PcbLayer::Copper(c), long);
                assert_eq!(long.into_string(), want[i]);
            }
        }
    }

    /// #2569: a layer that is not copper keeps its catalog name on a board.
    #[test]
    fn a_board_names_other_layers_as_a_footprint_does() {
        let i18n = I18n::en_us();
        let order = board_order(4);
        for layer in PcbLayer::all().filter(|l| !l.is_copper()) {
            assert_eq!(
                layer_name(&i18n, &order, layer).into_string(),
                role_layer_name(&i18n, layer).into_string(),
                "{layer:?}"
            );
        }
    }

    /// The house name of every layer kind (decided 2026-11-10; Silkscreen
    /// since 2026-11-18). Courtyard, Fab, Assembly, 3D Body, Fiducial and
    /// Designator keep descriptive names; the edge is the Board Outline row.
    fn house_name(layer: PcbLayer) -> String {
        use TechnicalLayer as T;
        let technical = |t: TechnicalLayer| match t {
            T::EdgeCuts => "Board Outline",
            T::Margin => "Margin",
            T::SilkscreenTop => "Top Silkscreen",
            T::SilkscreenBottom => "Bottom Silkscreen",
            T::SolderMaskTop => "Top Solder",
            T::SolderMaskBottom => "Bottom Solder",
            T::PasteTop => "Top Paste",
            T::PasteBottom => "Bottom Paste",
            T::AdhesiveTop => "Top Adhesive",
            T::AdhesiveBottom => "Bottom Adhesive",
            T::FabTop => "Top Fab",
            T::FabBottom => "Bottom Fab",
            T::AssemblyTop => "Top Assembly",
            T::AssemblyBottom => "Bottom Assembly",
            T::CourtyardTop => "Top Courtyard",
            T::CourtyardBottom => "Bottom Courtyard",
            T::Body3dTop => "Top 3D Body",
            T::Body3dBottom => "Bottom 3D Body",
            T::KeepoutTop => "Top Keep-Out Layer",
            T::KeepoutBottom => "Bottom Keep-Out Layer",
            T::FiducialTop => "Top Fiducial",
            T::FiducialBottom => "Bottom Fiducial",
            T::DesignatorTop => "Top Designator",
            T::DesignatorBottom => "Bottom Designator",
            T::Dimensions => "Dimensions",
            T::Notes => "Notes",
            T::DrillDrawing => "Drill Drawing",
            T::Eco1 => "ECO 1",
            T::Eco2 => "ECO 2",
        };
        match layer {
            PcbLayer::Copper(CopperLayer::Top) => "Top Layer".to_owned(),
            PcbLayer::Copper(CopperLayer::Bottom) => "Bottom Layer".to_owned(),
            PcbLayer::Copper(CopperLayer::Inner(n)) => format!("Mid-Layer {}", n.index()),
            PcbLayer::Mechanical(m) => format!("Mechanical {}", m.index()),
            PcbLayer::Technical(t) => technical(t).to_owned(),
        }
    }

    #[test]
    fn every_layer_kind_has_its_house_name() {
        let i18n = I18n::en_us();
        let mut seen = std::collections::HashSet::new();
        for layer in PcbLayer::all() {
            // Fluent wraps a placeable ($index) in bidi isolation marks.
            let name: String = role_layer_name(&i18n, layer)
                .into_string()
                .chars()
                .filter(|c| !matches!(c, '\u{2068}' | '\u{2069}'))
                .collect();
            assert_eq!(name, house_name(layer), "{layer:?}");
            assert!(seen.insert(name.clone()), "two layers named {name}");
        }
        assert_eq!(
            role_layer_name(&i18n, BOARD_OUTLINE).into_string(),
            "Board Outline"
        );
    }

    #[test]
    fn the_board_outline_swatch_is_the_drawn_board_edge_colour() {
        let edge = ResolvedTheme::from_canvas_colors(crate::styles::board_canvas_colors())
            .color(ColorSlot::BoardEdge);
        let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight);
        let swatch = layer_colour(BOARD_OUTLINE, &tokens);
        assert_eq!([swatch.r, swatch.g, swatch.b, swatch.a], edge);
    }

    /// Copper on the canvas is the colour its layer is listed with, on every
    /// copper layer and in both themes.
    #[test]
    fn copper_draws_in_its_swatch_colour() {
        use signex_types::theme::{ThemeId, theme_tokens};
        let theme = ResolvedTheme::from_canvas_colors(crate::styles::board_canvas_colors());
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = theme_tokens(id);
            for copper in CopperLayer::all() {
                let swatch = layer_colour(PcbLayer::Copper(copper), &tokens);
                let drawn = theme.color(copper_slot(copper));
                assert_eq!(
                    [swatch.r, swatch.g, swatch.b, swatch.a],
                    drawn,
                    "{copper:?}"
                );
            }
        }
    }

    /// A top track and pad and a bottom pad, as the canvas scene draws them,
    /// are their layers' swatch colours.
    #[test]
    fn drawn_track_and_pads_match_the_layers_panel_swatches() {
        use signex_gfx::scene::{DirtyFlags, Scene};
        use signex_renderer::pcb::{CopperInk, PadInput, PcbRenderer, PcbSnapshot, TraceInput};
        use signex_renderer::schematic::ViewRenderer;
        use signex_types::pcb::PadType;
        use signex_types::theme::{ThemeId, theme_tokens};

        let square = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let pad = |ink| PadInput {
            center: [0.5, 0.5],
            size_mm: [1.0, 1.0],
            outline: square.clone(),
            pad_type: PadType::Smd,
            drill_mm: 0.0,
            drill_outline: Vec::new(),
            net: 0,
            dimmed: false,
            ink: CopperInk::Layer(ink),
            shown_on: None,
        };
        let snapshot = PcbSnapshot {
            traces: vec![TraceInput {
                p0: [0.0, 0.0],
                p1: [5.0, 0.0],
                width_mm: 0.25,
                net: 1,
                dimmed: false,
                ink: CopperInk::Layer(CopperLayer::Top),
                object: signex_renderer::pcb::BoardObject::Tracks,
                flat_ends: false,
            }],
            pads: vec![pad(CopperLayer::Top), pad(CopperLayer::Bottom)],
            ..PcbSnapshot::default()
        };
        let theme = ResolvedTheme::from_canvas_colors(crate::styles::board_canvas_colors());
        let mut scene = Scene::default();
        PcbRenderer::build_scene(
            &snapshot,
            &theme,
            DirtyFlags::LINES | DirtyFlags::POLYGONS,
            &mut scene,
        );
        let swatch = |copper| {
            let c = layer_colour(
                PcbLayer::Copper(copper),
                &theme_tokens(ThemeId::GraphiteDark),
            );
            [c.r, c.g, c.b, c.a]
        };
        assert_eq!(scene.lines[0].color, swatch(CopperLayer::Top));
        assert_eq!(scene.top_polygons[0].fill_color, swatch(CopperLayer::Top));
        assert_eq!(
            scene.top_polygons[1].fill_color,
            swatch(CopperLayer::Bottom)
        );
    }

    /// A via and a through-hole pad showing no active copper layer are the
    /// Multi-Layer swatch.
    #[test]
    fn through_items_match_the_multi_layer_swatch() {
        use signex_gfx::scene::{DirtyFlags, Scene};
        use signex_renderer::pcb::{CopperInk, PadInput, PcbRenderer, PcbSnapshot, ViaInput};
        use signex_renderer::schematic::ViewRenderer;
        use signex_types::pcb::PadType;

        let snapshot = PcbSnapshot {
            vias: vec![ViaInput {
                center: [0.0, 0.0],
                diameter_mm: 0.8,
                drill_mm: 0.4,
                net: 1,
                dimmed: false,
                ink: CopperInk::MultiLayer,
                shown_on: None,
            }],
            pads: vec![PadInput {
                center: [0.5, 0.5],
                size_mm: [1.0, 1.0],
                outline: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                pad_type: PadType::Thru,
                drill_mm: 0.5,
                drill_outline: Vec::new(),
                net: 0,
                dimmed: false,
                ink: CopperInk::MultiLayer,
                shown_on: None,
            }],
            ..PcbSnapshot::default()
        };
        let theme = ResolvedTheme::from_canvas_colors(crate::styles::board_canvas_colors());
        let mut scene = Scene::default();
        PcbRenderer::build_scene(
            &snapshot,
            &theme,
            DirtyFlags::CIRCLES | DirtyFlags::POLYGONS,
            &mut scene,
        );
        let c = multi_layer_colour();
        let swatch = [c.r, c.g, c.b, c.a];
        assert_eq!(scene.circles[0].color, swatch, "via ring");
        assert_eq!(scene.top_polygons[0].fill_color, swatch, "THT pad");
        let palette = crate::styles::board_canvas_colors().board_layer_colors();
        assert_eq!(rgba(c), palette_rgba(palette.multi_layer));
    }

    fn rgba(c: Color) -> [u8; 4] {
        c.into_rgba8()
    }

    fn palette_rgba(c: ThemeColor) -> [u8; 4] {
        [c.r, c.g, c.b, c.a]
    }

    /// Every swatch is a board-palette colour: keep-out is the drawn
    /// keepout slot, copper and the other families their palette entry,
    /// and the light and dark chrome list the same colours.
    #[test]
    fn every_swatch_is_its_board_palette_colour() {
        use signex_types::theme::{ThemeId, theme_tokens};
        let canvas = crate::styles::board_canvas_colors();
        let theme = ResolvedTheme::from_canvas_colors(canvas);
        let colors = canvas.board_layer_colors();
        let light = theme_tokens(ThemeId::GraphiteLight);
        let dark = theme_tokens(ThemeId::GraphiteDark);
        let keepout = theme.color(ColorSlot::Keepout);
        let keepout_top = layer_colour(PcbLayer::Technical(TechnicalLayer::KeepoutTop), &light);
        assert_eq!(
            [keepout_top.r, keepout_top.g, keepout_top.b, keepout_top.a],
            keepout
        );
        // 2026-11-18: the bottom of a pair is its top, darker.
        let keepout_bottom = PcbLayer::Technical(TechnicalLayer::KeepoutBottom);
        let s = layer_colour(keepout_bottom, &light);
        assert!(luminance(s) < luminance(keepout_top));
        let top = layer_colour(PcbLayer::Copper(CopperLayer::Top), &light);
        assert_eq!(rgba(top), palette_rgba(colors.top_copper));
        let bottom = layer_colour(PcbLayer::Copper(CopperLayer::Bottom), &light);
        assert_eq!(rgba(bottom), palette_rgba(colors.bottom_copper));
        let silk = layer_colour(PcbLayer::Technical(TechnicalLayer::SilkscreenTop), &light);
        assert_eq!(rgba(silk), palette_rgba(colors.silkscreen));

        let t = colors.technical;
        let mut palette: Vec<[u8; 4]> = colors.layer_cycle.map(palette_rgba).to_vec();
        for pair in [
            t.adhesive,
            t.fab,
            t.assembly,
            t.courtyard,
            t.body_3d,
            t.fiducial,
            t.designator,
        ] {
            palette.extend([pair.top, pair.bottom].map(palette_rgba));
        }
        palette.extend(
            [
                colors.top_copper,
                colors.bottom_copper,
                colors.margin,
                colors.silkscreen,
                colors.solder_mask,
                colors.paste,
                pair_bottom(colors.silkscreen),
                pair_bottom(colors.solder_mask),
                pair_bottom(colors.paste),
                t.dimensions,
                t.notes,
                t.drill_drawing,
                t.eco_1,
                t.eco_2,
                canvas.board_edge_color(),
                canvas.keepout_color(),
            ]
            .map(palette_rgba),
        );
        for layer in PcbLayer::all().filter(|&l| l != keepout_bottom) {
            let swatch = layer_colour(layer, &light);
            assert!(palette.contains(&rgba(swatch)), "{layer:?}: {swatch:?}");
            assert_eq!(swatch, layer_colour(layer, &dark), "{layer:?}");
        }
    }

    /// Summed per-channel distance, the measure the theme tests use.
    fn apart(a: Color, b: Color) -> u32 {
        let (a, b) = (rgba(a), rgba(b));
        (0..3).map(|i| u32::from(a[i].abs_diff(b[i]))).sum()
    }

    fn luminance(c: Color) -> f32 {
        let lin = |v: f32| {
            if v <= 0.040_45 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
    }

    fn contrast(a: Color, b: Color) -> f32 {
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    fn theme_colour(c: ThemeColor) -> Color {
        Color::from_rgba8(c.r, c.g, c.b, f32::from(c.a) / 255.0)
    }

    fn hue_degrees(c: Color) -> f32 {
        let (max, min) = (c.r.max(c.g).max(c.b), c.r.min(c.g).min(c.b));
        let d = max - min;
        let h = if max == c.r {
            ((c.g - c.b) / d).rem_euclid(6.0)
        } else if max == c.g {
            (c.b - c.r) / d + 2.0
        } else {
            (c.r - c.g) / d + 4.0
        };
        h * 60.0
    }

    fn dark_tokens() -> ThemeTokens {
        signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteDark)
    }

    /// Every technical layer except the outline and keep-outs, which take
    /// their drawn slots.
    fn listed_technical() -> impl Iterator<Item = TechnicalLayer> {
        TechnicalLayer::ALL.into_iter().filter(|t| {
            !matches!(
                t,
                TechnicalLayer::EdgeCuts
                    | TechnicalLayer::KeepoutTop
                    | TechnicalLayer::KeepoutBottom
            )
        })
    }

    /// No two technical layers that can show together share a colour: same
    /// side, or either is board-wide. Copper, outline and keep-out are
    /// kept apart too.
    #[test]
    fn technical_layers_on_one_side_are_told_apart() {
        let tokens = dark_tokens();
        let colour = |t: TechnicalLayer| layer_colour(PcbLayer::Technical(t), &tokens);
        let fixed = [
            PcbLayer::Copper(CopperLayer::Top),
            PcbLayer::Copper(CopperLayer::Bottom),
            BOARD_OUTLINE,
            PcbLayer::Technical(TechnicalLayer::KeepoutTop),
        ];
        for a in listed_technical() {
            for b in listed_technical().filter(|&b| b != a) {
                let together = a.side().is_none() || b.side().is_none() || a.side() == b.side();
                let distance = apart(colour(a), colour(b));
                assert!(
                    !together || distance >= 48,
                    "{a:?} and {b:?} are {distance} apart"
                );
            }
            for f in fixed {
                let distance = apart(colour(a), layer_colour(f, &tokens));
                assert!(distance >= 48, "{a:?} and {f:?} are {distance} apart");
            }
        }
    }

    /// Every Top/Bottom pair (2026-11-18), silkscreen, solder, paste and
    /// keep-out included: the bottom is darker, in the top's hue.
    #[test]
    fn a_top_technical_layer_is_brighter_than_its_bottom() {
        let tokens = dark_tokens();
        let tops = TechnicalLayer::ALL
            .into_iter()
            .filter(|t| t.side() == Some(signex_types::pcb_layer::BoardSide::Top));
        for top in tops {
            let t = layer_colour(PcbLayer::Technical(top), &tokens);
            let b = layer_colour(PcbLayer::Technical(top.flipped()), &tokens);
            assert!(luminance(t) > luminance(b), "{top:?}");
            // A grey (the silkscreen) has no hue to keep.
            let grey = t.r == t.g && t.g == t.b;
            assert!(
                grey || (hue_degrees(t) - hue_degrees(b)).abs() < 10.0,
                "{top:?} pair is not one hue"
            );
        }
    }

    /// The Board Outline is magenta; the keep-out is its own, paler
    /// magenta, clearly apart from the outline.
    #[test]
    fn the_board_outline_is_magenta_and_the_keep_out_is_told_apart() {
        let tokens = dark_tokens();
        let outline = layer_colour(BOARD_OUTLINE, &tokens);
        let keepout = layer_colour(PcbLayer::Technical(TechnicalLayer::KeepoutTop), &tokens);
        for (name, c) in [("outline", outline), ("keep-out", keepout)] {
            let hue = hue_degrees(c);
            assert!((285.0..=330.0).contains(&hue), "{name} hue {hue}");
            assert!(c.r > 0.8 && c.b > 0.8 && c.g < c.r && c.g < c.b, "{name}");
        }
        assert!(apart(outline, keepout) >= 96, "outline and keep-out");
        assert!(luminance(keepout) > luminance(outline), "keep-out is paler");
    }

    /// Every swatch reads on the black board area and on the workspace.
    #[test]
    fn every_board_layer_colour_contrasts_with_the_board_and_workspace() {
        let canvas = crate::styles::board_canvas_colors();
        let grounds = [
            ("board area", theme_colour(canvas.board_area_color())),
            ("workspace", theme_colour(canvas.background)),
        ];
        let tokens = dark_tokens();
        let swatches = PcbLayer::all()
            .map(|l| (format!("{l:?}"), layer_colour(l, &tokens)))
            .chain([("Multi-Layer".to_owned(), multi_layer_colour())]);
        for (layer, swatch) in swatches {
            for (ground, g) in grounds {
                let ratio = contrast(swatch, g);
                assert!(ratio >= 3.0, "{layer} on the {ground}: {ratio:.2}");
            }
        }
    }

    /// The board palette lives on the Graphite Dark canvas, the one both
    /// themes draw boards with.
    #[test]
    fn the_board_layer_colours_are_set_on_the_dark_canvas() {
        use signex_types::theme::{ThemeId, canvas_colors};
        assert!(canvas_colors(ThemeId::GraphiteDark).board_layers.is_some());
        assert_eq!(
            crate::styles::board_canvas_colors().board_layer_colors(),
            canvas_colors(ThemeId::GraphiteDark).board_layer_colors()
        );
    }
}
