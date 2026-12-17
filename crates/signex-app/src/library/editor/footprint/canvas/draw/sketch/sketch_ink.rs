//! The sketch canvas ink (mockup row 187, mockup row 188): the colours sketch geometry,
//! constraint marks and dimension labels draw in, as one palette.
//!
//! Sketch mode paints the dark board ground on every theme (decision 7,
//! Caner 2026-11-20; `background::draw_backdrop`), and the sketch follows
//! the mockups on it: green fully constrained, blue under, red over, grey
//! for construction and an unsolved sketch, gold centerlines, orange
//! selection, pill-shaped marks and labels, reference dimensions in purple.
//! Like the board palette ([`crate::styles::board_canvas_colors`]) it does
//! not change with the theme. A conflict keeps the theme's danger colour.

use iced::Color;
use signex_types::theme::{ThemeId, theme_tokens};

use super::super::graphite::board_ink;
use crate::render_config::to_iced;

/// Colours of the sketch overlay.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SketchInk {
    /// Under-constrained geometry.
    pub under: Color,
    /// Fully constrained geometry.
    pub full: Color,
    /// Over-constrained geometry.
    pub over: Color,
    /// Geometry before any solve, and a circle's stroke before any solve.
    pub unsolved: Color,
    /// Construction lines (dashed).
    pub construction: Color,
    /// Centerlines.
    pub centerline: Color,
    /// Selected geometry and the accent of an edited value.
    pub selection: Color,
    /// DOF direction arrows.
    pub dof_arrow: Color,
    /// Text of a value label or constraint mark.
    pub label: Color,
    /// Inside of a label or mark.
    pub pill: Color,
    /// Border of a label or mark at rest.
    pub pill_border: Color,
    /// Dimension lines and their arrowheads.
    pub dimension: Color,
    /// A reference (driven) dimension: its label and lines.
    pub reference: Color,
    /// The parameter name in a bound dimension's `name · value` label
    /// (mockup row 187's name run). Like the rest of the sketch ink it
    /// is the same on every theme.
    pub parameter: Color,
}

impl SketchInk {
    /// The mockup palette on the board ground (graphite mockups, the
    /// shared sketcher block's `C` palette). The pills take the Graphite
    /// Dark chrome tokens, the ground the board is painted in; the
    /// constraint-state hues and the label ink are the mockup's own.
    pub(crate) fn board() -> Self {
        let chrome = theme_tokens(ThemeId::GraphiteDark);
        let ink = board_ink();
        let token =
            |slot: Option<signex_types::theme::Color>, fallback| to_iced(&slot.unwrap_or(fallback));
        Self {
            under: ink.sketch_under,
            full: ink.sketch_full,
            over: ink.sketch_over,
            unsolved: ink.sketch_grey,
            construction: ink.sketch_grey,
            centerline: ink.sketch_centerline,
            selection: ink.sketch_selection,
            dof_arrow: ink.sketch_dof_arrow,
            label: ink.sketch_label,
            pill: token(chrome.extended.raised, chrome.panel_bg),
            pill_border: token(chrome.extended.line_strong, chrome.border),
            dimension: ink.sketch_dimension,
            reference: ink.sketch_reference,
            parameter: ink.sketch_under,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::graphite::board_look;
    use super::*;

    /// `0xRRGGBB` as an opaque colour.
    const fn hex(rgb: u32) -> Color {
        Color::from_rgb(
            ((rgb >> 16) & 0xFF) as f32 / 255.0,
            ((rgb >> 8) & 0xFF) as f32 / 255.0,
            (rgb & 0xFF) as f32 / 255.0,
        )
    }

    /// Perceived brightness of `c`, 0 (black) to 1 (white).
    fn luminance(c: Color) -> f32 {
        0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b
    }

    #[test]
    fn the_sketch_takes_the_mockup_palette() {
        let ink = SketchInk::board();
        assert_eq!(ink.full, hex(0x7FD1A0), "green when fully constrained");
        assert_eq!(ink.under, hex(0xA9C2FF));
        assert_eq!(ink.over, hex(0xF2A093));
        assert_eq!(ink.reference, hex(0xC9A0FF));
        assert_eq!(ink.pill, hex(0x1D1F23));
    }

    #[test]
    fn every_mark_reads_on_the_board_ground() {
        let ink = SketchInk::board();
        let ground = board_look().bg;
        for c in [ink.under, ink.full, ink.label, ink.reference] {
            assert!(
                (luminance(c) - luminance(ground)).abs() > 0.3,
                "{c:?} on {ground:?}"
            );
        }
    }
}
