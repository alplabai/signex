//! The colour each board layer is drawn and listed in (#2387, #2562): the one
//! layer-to-colour lookup. The renderer draws the board scene with it and the
//! board palette chips list it. Colours are RGBA in 0..1, as the renderer
//! draws them.

use super::{BoardLayerColors, CanvasColors, Color, pair_bottom};
use crate::pcb_layer::{CopperLayer, PcbLayer, TechnicalLayer};

/// The bottom keep-out layer is the keep-out colour at this share of its
/// channels, as `pair_bottom` darkens every other pair's bottom.
const PAIR_BOTTOM_SHARE: f32 = 0.8;

impl Color {
    /// This colour as RGBA in 0..1.
    pub fn to_rgba_f32(self) -> [f32; 4] {
        [
            f32::from(self.r) / 255.0,
            f32::from(self.g) / 255.0,
            f32::from(self.b) / 255.0,
            f32::from(self.a) / 255.0,
        ]
    }
}

/// The board layer colour table and the two inks that are not in it: the
/// board edge and the keep-out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoardLayerPalette {
    pub layers: BoardLayerColors,
    /// The Board Outline colour.
    pub edge: [f32; 4],
    /// The top keep-out colour; the bottom keep-out is it darkened.
    pub keepout: [f32; 4],
}

impl BoardLayerPalette {
    /// The palette `canvas` draws boards in.
    pub fn from_canvas(canvas: &CanvasColors) -> Self {
        Self {
            layers: canvas.board_layer_colors(),
            edge: canvas.board_edge_color().to_rgba_f32(),
            keepout: canvas.keepout_color().to_rgba_f32(),
        }
    }

    /// The palette colour of `layer`. The Board Outline and the keep-out
    /// layers take the edge and keep-out inks; every other layer its table
    /// colour.
    pub fn layer_rgba(&self, layer: PcbLayer) -> [f32; 4] {
        use TechnicalLayer as T;
        let colors = &self.layers;
        match layer {
            PcbLayer::Technical(T::EdgeCuts) => self.edge,
            PcbLayer::Technical(T::KeepoutTop) => self.keepout,
            PcbLayer::Technical(T::KeepoutBottom) => {
                let [r, g, b, a] = self.keepout;
                let dim = PAIR_BOTTOM_SHARE;
                [r * dim, g * dim, b * dim, a]
            }
            PcbLayer::Copper(copper) => self.copper_rgba(copper),
            PcbLayer::Mechanical(m) => {
                let cycle = &colors.layer_cycle;
                cycle[usize::from(m.index()) % cycle.len()].to_rgba_f32()
            }
            PcbLayer::Technical(t) => match technical_colour(colors, t) {
                Some(c) => c.to_rgba_f32(),
                None => self.edge,
            },
        }
    }

    /// The colour of copper on `copper`: red top, blue bottom, and the layer
    /// cycle by inner layer number.
    pub fn copper_rgba(&self, copper: CopperLayer) -> [f32; 4] {
        let colors = &self.layers;
        let colour = match copper {
            CopperLayer::Top => colors.top_copper,
            CopperLayer::Bottom => colors.bottom_copper,
            CopperLayer::Inner(n) => {
                colors.layer_cycle[usize::from(n.index()) % colors.layer_cycle.len()]
            }
        };
        colour.to_rgba_f32()
    }
}

/// A technical layer's own table colour; `None` for the layers drawn in an
/// ink of their own.
fn technical_colour(colors: &BoardLayerColors, layer: TechnicalLayer) -> Option<Color> {
    use TechnicalLayer as T;
    let t = &colors.technical;
    Some(match layer {
        T::Margin => colors.margin,
        T::SilkscreenTop => colors.silkscreen,
        T::SilkscreenBottom => pair_bottom(colors.silkscreen),
        T::SolderMaskTop => colors.solder_mask,
        T::SolderMaskBottom => pair_bottom(colors.solder_mask),
        T::PasteTop => colors.paste,
        T::PasteBottom => pair_bottom(colors.paste),
        T::AdhesiveTop => t.adhesive.top,
        T::AdhesiveBottom => t.adhesive.bottom,
        T::FabTop => t.fab.top,
        T::FabBottom => t.fab.bottom,
        T::AssemblyTop => t.assembly.top,
        T::AssemblyBottom => t.assembly.bottom,
        T::CourtyardTop => t.courtyard.top,
        T::CourtyardBottom => t.courtyard.bottom,
        T::Body3dTop => t.body_3d.top,
        T::Body3dBottom => t.body_3d.bottom,
        T::FiducialTop => t.fiducial.top,
        T::FiducialBottom => t.fiducial.bottom,
        T::DesignatorTop => t.designator.top,
        T::DesignatorBottom => t.designator.bottom,
        T::Dimensions => t.dimensions,
        T::Notes => t.notes,
        T::DrillDrawing => t.drill_drawing,
        T::Eco1 => t.eco_1,
        T::Eco2 => t.eco_2,
        T::EdgeCuts | T::KeepoutTop | T::KeepoutBottom => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{ThemeId, canvas_colors};

    #[test]
    fn a_keepout_bottom_is_the_keepout_darkened() {
        let palette = BoardLayerPalette::from_canvas(&canvas_colors(ThemeId::GraphiteDark));
        let top = palette.layer_rgba(PcbLayer::Technical(TechnicalLayer::KeepoutTop));
        let bottom = palette.layer_rgba(PcbLayer::Technical(TechnicalLayer::KeepoutBottom));
        assert_eq!(top, palette.keepout);
        assert_eq!(bottom[0], top[0] * PAIR_BOTTOM_SHARE);
        assert_eq!(bottom[3], top[3]);
    }

    #[test]
    fn the_board_outline_takes_the_edge_ink() {
        let palette = BoardLayerPalette::from_canvas(&canvas_colors(ThemeId::GraphiteDark));
        let edge = palette.layer_rgba(PcbLayer::Technical(TechnicalLayer::EdgeCuts));
        assert_eq!(edge, palette.edge);
    }
}
