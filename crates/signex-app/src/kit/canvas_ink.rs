//! The painter's palette of the canvas chrome: the colours the schematic
//! canvas draws its own affordances with (tool chips, placement ghosts,
//! previews, drag guides, the dimming wash), as opposed to document data
//! (nets, layers, user-picked colours) and to the theme's token inks
//! ([`crate::canvas::GraphiteCanvasInk`]).
//!
//! One named field per role. Dark uses the same values as Light, so the
//! look is unchanged in both themes (Caner, 2026-12-05). The raw colour
//! constructors live here and nowhere in the draw code.

use iced::Color;
use signex_types::theme::{ThemeId, ThemeTokens, theme_tokens};

/// The chrome colours of the canvas, one per role.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CanvasInk {
    /// The neutral cursor X painted at the placement point.
    pub placement_cross: Color,
    /// The armed net-colour pencil when the colour is the clear sentinel.
    pub pen_clear: Color,
    /// The pencil's contrast outline.
    pub pen_outline: Color,
    /// The pencil's nib.
    pub pen_nib: Color,
    /// The tool-name chip's fill.
    pub tool_chip_fill: Color,
    /// The readout chip's fill (a measurement, an image's size).
    pub readout_chip_fill: Color,
    /// Text on either chip.
    pub chip_text: Color,
    /// A shape or measurement being drawn.
    pub amber: Color,
    /// A lasso being drawn, the selection blue.
    pub lasso_blue: Color,
    /// A placement ghost's lines and text.
    pub ghost: Color,
    /// A placement ghost's fill.
    pub ghost_fill: Color,
    /// A dragged field's guide line and anchor dot.
    pub drag_anchor: Color,
    /// The X on each connection point of a dragged object.
    pub drag_cross: Color,
    /// The box-select rectangle's fill.
    pub marquee_fill: Color,
    /// The box-select rectangle's outline.
    pub marquee_edge: Color,
    /// The wash over everything but the auto-focused part.
    pub dim_wash: Color,
    /// The ring and cross of an informational ERC finding, before the
    /// contrast pull against the sheet.
    pub erc_info: Color,
    // Symbol editor canvas and 3D preview (#3567).
    /// The fill of a left-to-right (window) box selection.
    pub window_select_fill: Color,
    /// The outline of a left-to-right (window) box selection.
    pub window_select_edge: Color,
    /// The fill of a right-to-left (crossing) box selection.
    pub crossing_select_fill: Color,
    /// The outline of a right-to-left (crossing) box selection.
    pub crossing_select_edge: Color,
    /// The ground behind the 3D footprint preview.
    pub model_view_backdrop: Color,
    /// The hint label in the corner of the 3D footprint preview.
    pub model_view_label: Color,
}

impl CanvasInk {
    /// The canvas ink for `tokens`. The chrome is the same under every
    /// Graphite theme, so the tokens do not change it.
    #[must_use]
    pub fn from_tokens(_tokens: &ThemeTokens) -> Self {
        Self {
            placement_cross: Color::from_rgba(0.55, 0.55, 0.58, 0.9),
            pen_clear: Color::from_rgb(0.75, 0.75, 0.75),
            pen_outline: Color::from_rgba(0.0, 0.0, 0.0, 0.45),
            pen_nib: Color::from_rgb(0.15, 0.15, 0.15),
            tool_chip_fill: Color::from_rgba(0.0, 0.0, 0.0, 0.65),
            readout_chip_fill: Color::from_rgba(0.0, 0.0, 0.0, 0.75),
            chip_text: Color::from_rgba(1.0, 1.0, 1.0, 0.95),
            amber: Color::from_rgb(0.94, 0.74, 0.28),
            lasso_blue: Color::from_rgb(0.24, 0.62, 0.97),
            ghost: Color::from_rgba(0.3, 0.8, 1.0, 0.7),
            ghost_fill: Color::from_rgba(0.3, 0.8, 1.0, 0.15),
            drag_anchor: Color::from_rgb(0.3, 0.7, 1.0),
            drag_cross: Color::from_rgb(1.0, 0.3, 0.3),
            marquee_fill: Color::from_rgba(0.2, 0.4, 0.8, 0.15),
            marquee_edge: Color::from_rgba(0.3, 0.5, 1.0, 0.7),
            dim_wash: Color::from_rgba(0.05, 0.05, 0.08, 0.55),
            erc_info: Color::from_rgb(0.30, 0.55, 0.85),
            // Symbol editor canvas and 3D preview (#3567).
            window_select_fill: Color::from_rgba(0.15, 0.45, 0.95, 0.08),
            window_select_edge: Color::from_rgba(0.15, 0.45, 0.95, 0.90),
            crossing_select_fill: Color::from_rgba(0.1, 0.85, 0.25, 0.08),
            crossing_select_edge: Color::from_rgba(0.1, 0.85, 0.25, 0.90),
            model_view_backdrop: Color::from_rgb(0.06, 0.07, 0.08),
            model_view_label: Color::from_rgba(0.85, 0.88, 0.92, 0.55),
        }
    }

    /// The canvas ink of theme `id`.
    #[must_use]
    pub fn for_theme(id: ThemeId) -> Self {
        Self::from_tokens(&theme_tokens(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every role holds its exact value in both Graphite themes, and the two
    /// themes agree.
    #[test]
    fn each_role_has_its_value_in_both_themes() {
        let light = CanvasInk::for_theme(ThemeId::GraphiteLight);
        let dark = CanvasInk::for_theme(ThemeId::GraphiteDark);
        assert_eq!(light, dark);
        for ink in [light, dark] {
            assert_eq!(ink.placement_cross, Color::from_rgba(0.55, 0.55, 0.58, 0.9));
            assert_eq!(ink.pen_clear, Color::from_rgb(0.75, 0.75, 0.75));
            assert_eq!(ink.pen_outline, Color::from_rgba(0.0, 0.0, 0.0, 0.45));
            assert_eq!(ink.pen_nib, Color::from_rgb(0.15, 0.15, 0.15));
            assert_eq!(ink.tool_chip_fill, Color::from_rgba(0.0, 0.0, 0.0, 0.65));
            assert_eq!(ink.readout_chip_fill, Color::from_rgba(0.0, 0.0, 0.0, 0.75));
            assert_eq!(ink.chip_text, Color::from_rgba(1.0, 1.0, 1.0, 0.95));
            assert_eq!(ink.amber, Color::from_rgb(0.94, 0.74, 0.28));
            assert_eq!(ink.lasso_blue, Color::from_rgb(0.24, 0.62, 0.97));
            assert_eq!(ink.ghost, Color::from_rgba(0.3, 0.8, 1.0, 0.7));
            assert_eq!(ink.ghost_fill, Color::from_rgba(0.3, 0.8, 1.0, 0.15));
            assert_eq!(ink.drag_anchor, Color::from_rgb(0.3, 0.7, 1.0));
            assert_eq!(ink.drag_cross, Color::from_rgb(1.0, 0.3, 0.3));
            assert_eq!(ink.marquee_fill, Color::from_rgba(0.2, 0.4, 0.8, 0.15));
            assert_eq!(ink.marquee_edge, Color::from_rgba(0.3, 0.5, 1.0, 0.7));
            assert_eq!(ink.dim_wash, Color::from_rgba(0.05, 0.05, 0.08, 0.55));
            assert_eq!(ink.erc_info, Color::from_rgb(0.30, 0.55, 0.85));
            // Symbol editor canvas and 3D preview (#3567).
            assert_eq!(
                ink.window_select_fill,
                Color::from_rgba(0.15, 0.45, 0.95, 0.08)
            );
            assert_eq!(
                ink.window_select_edge,
                Color::from_rgba(0.15, 0.45, 0.95, 0.90)
            );
            assert_eq!(
                ink.crossing_select_fill,
                Color::from_rgba(0.1, 0.85, 0.25, 0.08)
            );
            assert_eq!(
                ink.crossing_select_edge,
                Color::from_rgba(0.1, 0.85, 0.25, 0.90)
            );
            assert_eq!(ink.model_view_backdrop, Color::from_rgb(0.06, 0.07, 0.08));
            assert_eq!(
                ink.model_view_label,
                Color::from_rgba(0.85, 0.88, 0.92, 0.55)
            );
        }
    }
}
