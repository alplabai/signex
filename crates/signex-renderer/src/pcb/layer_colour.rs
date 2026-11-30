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
    use signex_types::theme::{ThemeId, canvas_colors};

    use super::*;

    /// The renderer draws every layer in the colour the signex-types lookup
    /// gives for the same canvas colours (#2562).
    #[test]
    fn every_layer_is_drawn_in_the_shared_lookup_colour() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let canvas = canvas_colors(id);
            let theme = ResolvedTheme::from_canvas_colors(canvas);
            let shared = BoardLayerPalette::from_canvas(&canvas);
            for layer in PcbLayer::all() {
                assert_eq!(
                    theme.board_layer_color(layer),
                    shared.layer_rgba(layer),
                    "{id:?} {layer:?}"
                );
            }
        }
    }

    /// Copper takes the colour of the slot copper geometry is drawn in.
    #[test]
    fn copper_matches_its_copper_slot() {
        let theme = ResolvedTheme::from_theme_id(ThemeId::GraphiteDark);
        for copper in signex_types::pcb_layer::CopperLayer::all() {
            assert_eq!(
                theme.board_layer_color(PcbLayer::Copper(copper)),
                theme.color(super::super::copper_slot(copper)),
                "{copper:?}"
            );
        }
    }
}
