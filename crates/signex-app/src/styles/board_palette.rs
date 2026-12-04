//! The board canvas palette and the line-art palette (#2523).
//!
//! [`BoardPalette`], [`BoardSwatch`], [`LineArtPalette`] and [`LineArtRole`]
//! live in `signex_widgets::board_palette` (#2562), so the chrome catalog
//! lists the swatches the app draws; they are re-exported here. The board
//! 3D view's backdrop and caption stay with the app.

use iced::Color;
use signex_gfx::camera3d::LightingPreset;

use crate::kit::chrome_faces::paint;

pub use signex_widgets::board_palette::{BoardPalette, BoardSwatch, LineArtPalette, LineArtRole};

/// The backdrop of the board 3D view under one lighting preset (mockup row 175): a
/// vertical gradient from `top` to `bottom`. It follows the preset only and
/// is the same in both themes (DECISIONS, the 2026-11-19 board 3D view toolbar row); the toolbar's
/// lighting swatch shows the same gradient.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LightingBackdrop {
    pub top: Color,
    pub bottom: Color,
}

impl LightingBackdrop {
    /// The backdrop of `preset`.
    pub const fn of(preset: LightingPreset) -> Self {
        let (top, bottom) = match preset {
            LightingPreset::Studio => ([0xE8, 0xE8, 0xEA], [0xBF, 0xC2, 0xC7]),
            LightingPreset::Workshop => ([0xEA, 0xDB, 0xC6], [0x9C, 0x87, 0x70]),
            LightingPreset::Outdoor => ([0xBF, 0xD8, 0xF2], [0x9D, 0xB3, 0x8A]),
            LightingPreset::Dark => ([0x2A, 0x2D, 0x33], [0x0E, 0x0F, 0x12]),
        };
        Self {
            top: paint::opaque8(top[0], top[1], top[2]),
            bottom: paint::opaque8(bottom[0], bottom[1], bottom[2]),
        }
    }
}

/// The quiet caption on the board 3D view (its interaction hint): the board
/// canvas label grey, readable on every lighting backdrop.
pub const BOARD_3D_CAPTION: Color = paint::opaque8(0x5C, 0x5E, 0x63);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::styles::{ti, tokens};
    use signex_renderer::pcb::BOARD_OUTLINE;
    use signex_types::pcb_layer::{CopperLayer, PcbLayer, TechnicalLayer};
    use signex_types::theme::{ThemeId, theme_tokens};

    fn hex(c: Color) -> String {
        let [r, g, b, _] = c.into_rgba8();
        format!("#{r:02X}{g:02X}{b:02X}")
    }

    /// The palette does not follow the chrome theme.
    #[test]
    fn both_themes_share_one_board_palette() {
        let palette = BoardPalette::new();
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = theme_tokens(id);
            for swatch in BoardSwatch::ALL {
                let listed = crate::pcb_canvas::layer_style::layer_colour(swatch.layer(), &tokens);
                assert_eq!(listed, palette.swatch(swatch), "{id:?} {swatch:?}");
            }
        }
    }

    #[test]
    fn line_art_strokes_follow_the_chrome_inks() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = theme_tokens(id);
            let art = LineArtPalette::from_tokens(&tokens);
            assert_eq!(art.layer_stroke(BOARD_OUTLINE), ti(tokens.text));
            assert_eq!(
                art.layer_stroke(PcbLayer::Copper(CopperLayer::Top)),
                ti(tokens.text_secondary)
            );
            let resolved = tokens::resolve(&tokens);
            assert_eq!(
                art.layer_stroke(PcbLayer::Technical(TechnicalLayer::SilkscreenTop)),
                resolved.ink3
            );
            assert_eq!(
                art.layer_stroke(PcbLayer::Technical(TechnicalLayer::CourtyardTop)),
                resolved.ink4
            );
            assert_eq!(art.stroke(LineArtRole::Callout), resolved.accent_text);
        }
    }

    /// With no extended inks set, line art and the resolved tokens take the
    /// same fallbacks.
    #[test]
    fn line_art_and_resolved_tokens_share_their_fallbacks() {
        let mut tokens = theme_tokens(ThemeId::GraphiteDark);
        tokens.extended = Default::default();
        let art = LineArtPalette::from_tokens(&tokens);
        let resolved = tokens::resolve(&tokens);
        assert_eq!(art.ink3, resolved.ink3);
        assert_eq!(art.ink4, resolved.ink4);
        assert_eq!(art.callout, resolved.accent_text);
        assert_eq!(art.ink4, tokens::disabled_text(&tokens));
    }

    /// The board canvas colours, the board layer lookup and the multi-layer
    /// colour the app draws with are the moved palette's, so the catalog and
    /// the canvas cannot drift (#2562).
    #[test]
    fn the_app_draws_with_the_moved_palette() {
        let canvas = crate::styles::board_canvas_colors();
        assert_eq!(
            ti(canvas.board_area_color()),
            BoardPalette::new().board_area
        );
        assert_eq!(BoardSwatch::BoardEdge.layer(), BOARD_OUTLINE);
        let theme = signex_renderer::theme::ResolvedTheme::from_canvas_colors(canvas);
        let [r, g, b, a] = theme.color(signex_gfx::style::ColorSlot::MultiLayer);
        assert_eq!(BoardPalette::new().multi_layer, Color { r, g, b, a });
        let palette = BoardPalette::new();
        for layer in PcbLayer::all() {
            let [r, g, b, a] = theme.board_layer_color(layer);
            assert_eq!(palette.layer(layer), Color { r, g, b, a }, "{layer:?}");
        }
    }

    /// A colour saved for one board's layer wins; other layers keep the
    /// palette's.
    #[test]
    fn a_saved_layer_colour_still_wins() {
        use crate::pcb_canvas::layer_style::painted_layer_colour;
        use signex_renderer::pcb::BoardPaint;
        let palette = BoardPalette::new();
        let top = PcbLayer::Copper(CopperLayer::Top);
        let bottom = PcbLayer::Copper(CopperLayer::Bottom);
        let mut paint = BoardPaint::default();
        paint.set_colour(top, Some([0x12, 0x34, 0x56]));
        assert_eq!(hex(painted_layer_colour(&paint, top)), "#123456");
        assert_eq!(painted_layer_colour(&paint, bottom), palette.layer(bottom));
        assert_eq!(
            painted_layer_colour(&BoardPaint::default(), top),
            palette.layer(top)
        );
    }

    /// Each lighting preset's backdrop is the approved gradient; it takes no
    /// theme, so both themes draw the same one.
    #[test]
    fn the_3d_backdrops_are_the_approved_gradients() {
        let expected = [
            (LightingPreset::Studio, "#E8E8EA", "#BFC2C7"),
            (LightingPreset::Workshop, "#EADBC6", "#9C8770"),
            (LightingPreset::Outdoor, "#BFD8F2", "#9DB38A"),
            (LightingPreset::Dark, "#2A2D33", "#0E0F12"),
        ];
        for (preset, top, bottom) in expected {
            let backdrop = LightingBackdrop::of(preset);
            assert_eq!(hex(backdrop.top), top, "{preset:?}");
            assert_eq!(hex(backdrop.bottom), bottom, "{preset:?}");
        }
        assert_eq!(LightingPreset::ALL.len(), expected.len());
    }
}
