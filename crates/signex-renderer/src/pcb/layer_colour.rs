//! The colour a board layer is drawn in, and listed with in the Layers
//! panel (#2387): one lookup for both, `signex_types::theme::BoardLayerPalette`
//! (#2562), fed this theme's layer table and its edge and keep-out slots.

use signex_gfx::style::ColorSlot;
use signex_types::pcb_layer::PcbLayer;
use signex_types::theme::BoardLayerPalette;

use super::CopperInk;
use crate::theme::ResolvedTheme;

impl ResolvedTheme {
    /// The colour of `layer`: the one the view gave it (#2363), at the
    /// palette colour's alpha, else the palette's.
    pub fn board_layer_color(&self, layer: PcbLayer) -> [f32; 4] {
        let palette = self.board_layer_palette().layer_rgba(layer);
        match self.paint().colour(layer) {
            Some([r, g, b]) => [
                f32::from(r) / 255.0,
                f32::from(g) / 255.0,
                f32::from(b) / 255.0,
                palette[3],
            ],
            None => palette,
        }
    }

    /// The colour copper drawn in `ink` takes; `fallback` for copper on no
    /// layer this build knows.
    pub fn copper_ink_color(&self, ink: CopperInk, fallback: ColorSlot) -> [f32; 4] {
        match ink {
            CopperInk::Layer(layer) => self.board_layer_color(PcbLayer::Copper(layer)),
            _ => self.color(ink.slot(fallback)),
        }
    }

    /// This theme's board palette: its layer table, and the Board Outline and
    /// keep-out layers in the slots their own geometry is drawn in.
    pub fn board_layer_palette(&self) -> BoardLayerPalette {
        BoardLayerPalette {
            layers: *self.board_layers(),
            edge: self.color(ColorSlot::BoardEdge),
            keepout: self.color(ColorSlot::Keepout),
        }
    }
}

#[cfg(test)]
mod tests {
    use signex_types::pcb_layer::{BOARD_OUTLINE, CopperLayer, TechnicalLayer};
    use signex_types::theme::{ThemeId, canvas_colors};

    use super::*;

    const EDGE: [f32; 4] = [0.1, 0.2, 0.3, 1.0];
    const KEEPOUT: [f32; 4] = [0.4, 0.5, 0.6, 1.0];

    /// The Board Outline and keep-out layers take the theme's BoardEdge and
    /// Keepout slots, not the canvas colours, as the built-in theme's do;
    /// copper takes the layer table, whatever its slot holds (#2562).
    #[test]
    fn edge_and_keepout_come_from_the_slots_and_copper_from_the_table() {
        let canvas = canvas_colors(ThemeId::GraphiteDark);
        let theme = ResolvedTheme::from_canvas_colors(canvas)
            .with_slot(ColorSlot::BoardEdge, EDGE)
            .with_slot(ColorSlot::Keepout, KEEPOUT)
            .with_slot(ColorSlot::TopCopper, [0.0, 0.0, 0.0, 1.0]);
        assert_ne!(EDGE, canvas.board_edge_color().to_rgba_f32());
        assert_ne!(KEEPOUT, canvas.keepout_color().to_rgba_f32());
        assert_eq!(theme.board_layer_color(BOARD_OUTLINE), EDGE);
        let keepout = |t| theme.board_layer_color(PcbLayer::Technical(t));
        assert_eq!(keepout(TechnicalLayer::KeepoutTop), KEEPOUT);
        let [r, g, b, a] = KEEPOUT;
        assert_eq!(
            keepout(TechnicalLayer::KeepoutBottom),
            [r * 0.8, g * 0.8, b * 0.8, a]
        );
        let top = theme.board_layer_color(PcbLayer::Copper(CopperLayer::Top));
        assert_eq!(top, canvas.board_layer_colors().top_copper.to_rgba_f32());
    }

    /// The built-in theme draws the Board Outline in its own edge slot.
    #[test]
    fn the_builtin_theme_keeps_its_own_edge_ink() {
        let theme = ResolvedTheme::builtin_default();
        let edge = theme.color(ColorSlot::BoardEdge);
        assert_eq!(theme.board_layer_color(BOARD_OUTLINE), edge);
    }

    /// Copper takes the colour of the slot copper geometry is drawn in.
    #[test]
    fn copper_matches_its_copper_slot() {
        let theme = ResolvedTheme::from_theme_id(ThemeId::GraphiteDark);
        for copper in CopperLayer::all() {
            assert_eq!(
                theme.board_layer_color(PcbLayer::Copper(copper)),
                theme.color(super::super::copper_slot(copper)),
                "{copper:?}"
            );
        }
    }
}
