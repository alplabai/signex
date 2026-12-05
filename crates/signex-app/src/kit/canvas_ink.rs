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

    // Footprint editor canvas (#3567).
    /// The footprint canvas's grid lines on the plain ground (dark navy).
    pub board_grid: Color,
    /// The origin crosshair on the Graphite board ground.
    pub board_origin: Color,
    /// The origin crosshair on the black pads canvas.
    pub origin_cross: Color,
    /// A dashed guide line.
    pub guide_line: Color,
    /// The sketch cursor's cross arms and resize arrow.
    pub cursor_mark: Color,
    /// The square around the snapped reticle.
    pub cursor_frame: Color,
    /// The halo behind the resize arrow.
    pub cursor_halo: Color,
    /// The pad placement ghost's fill.
    pub pad_ghost_fill: Color,
    /// The pad placement ghost's fill while placement is paused.
    pub pad_ghost_fill_paused: Color,
    /// The pad placement ghost's outline.
    pub pad_ghost_stroke: Color,
    /// The pad placement ghost's outline while placement is paused.
    pub pad_ghost_stroke_paused: Color,
    /// The ghost's drill hole, also the via ghost's.
    pub pad_ghost_hole: Color,
    /// The ghost's drill hole while placement is paused.
    pub pad_ghost_hole_paused: Color,
    /// The via placement ghost's disc.
    pub via_ghost_copper: Color,
    /// The via placement ghost's rim.
    pub via_ghost_outline: Color,
    /// A pad's number text.
    pub pad_number: Color,
    /// The track and shape tool previews in the pads modes.
    pub pad_tool_ghost: Color,
    /// The rim of an unselected pad's drill hole.
    pub hole_edge: Color,
    /// A pad not yet renumbered.
    pub renumber_dim: Color,
    /// The renumber overlay's outline and tag text.
    pub renumber_ink: Color,
    /// The "next" and "old to new" tags' fill.
    pub renumber_tag_fill: Color,
    /// A renumbered pad's tick and the order path.
    pub renumber_done: Color,
    /// The replica dot beside a pad.
    pub pad_marker_fill: Color,
    /// The replica dot's outline.
    pub pad_marker_edge: Color,
    /// The "+N" replica badge's fill.
    pub replica_badge_fill: Color,
    /// The "+N" replica badge's outline.
    pub replica_badge_edge: Color,
    /// The touching line and the lasso's line and vertices.
    pub touch_lasso_line: Color,
    /// The lasso's and the drag rectangle's fill.
    pub select_fill: Color,
    /// The drag rectangle's outline.
    pub select_rect_edge: Color,
    /// A circle's diameter handle.
    pub handle_fill: Color,
    /// The diameter handle's rim while unsolved.
    pub handle_edge_unsolved: Color,
    /// The plate of a selected closed loop without a role.
    pub loop_selected_plate: Color,
    /// The plate of an idle closed loop without a role.
    pub loop_idle_plate: Color,
    /// Selected sketch geometry, and what draws as selected with it.
    pub selection_orange: Color,
    /// The snap glyph, dark enough for a dark and a white ground.
    pub snap_glyph: Color,
    /// The sketch tool's dashed preview.
    pub tool_ghost: Color,
    /// The focused live-dimension pill's plate.
    pub pill_focus_plate: Color,
    /// The focused pill's border, and the typed-value plate's.
    pub pill_focus_edge: Color,
    /// The focused pill's text.
    pub pill_focus_text: Color,
    /// A live-dimension pill's plate.
    pub pill_plate: Color,
    /// A live-dimension pill's border.
    pub pill_edge: Color,
    /// A live-dimension pill's text, and the typed value's.
    pub pill_text: Color,
    /// The typed-value plate beside the cursor.
    pub buffer_plate: Color,
    /// An under-constrained mark, and a bound dimension's parameter name.
    pub sketch_under: Color,
    /// A fully constrained mark.
    pub sketch_full: Color,
    /// An over-constrained mark.
    pub sketch_over: Color,
    /// An unsolved mark and construction geometry.
    pub sketch_grey: Color,
    /// A centreline.
    pub sketch_centerline: Color,
    /// The selection ring on a sketch mark.
    pub sketch_selection: Color,
    /// The degree-of-freedom arrows.
    pub sketch_dof_arrow: Color,
    /// A label's text.
    pub sketch_label: Color,
    /// Dimension lines and their arrowheads.
    pub sketch_dimension: Color,
    /// A reference (driven) dimension.
    pub sketch_reference: Color,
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

            // Footprint editor canvas (#3567).
            board_grid: Color::from_rgb(0.32, 0.36, 0.55),
            board_origin: Color::from_rgb8(0xD1, 0x6B, 0xA5),
            origin_cross: Color::from_rgba(1.0, 0.95, 0.30, 0.85),
            guide_line: Color::from_rgba(0.30, 0.85, 0.95, 0.55),
            cursor_mark: Color::from_rgba(0.94, 0.94, 0.94, 0.95),
            cursor_frame: Color::from_rgba(0.55, 0.76, 1.0, 1.0),
            cursor_halo: Color::from_rgba(0.0, 0.0, 0.0, 0.75),
            pad_ghost_fill: Color::from_rgb(0.85, 0.20, 0.20),
            pad_ghost_fill_paused: Color::from_rgb(0.55, 0.55, 0.55),
            pad_ghost_stroke: Color::from_rgb(1.0, 1.0, 1.0),
            pad_ghost_stroke_paused: Color::from_rgb(0.40, 0.40, 0.40),
            pad_ghost_hole: Color::from_rgba(0.05, 0.05, 0.05, 0.95),
            pad_ghost_hole_paused: Color::from_rgba(0.10, 0.10, 0.10, 0.85),
            via_ghost_copper: Color::from_rgba(0.20, 0.75, 0.40, 0.85),
            via_ghost_outline: Color::from_rgba(0.10, 0.95, 0.50, 1.0),
            pad_number: Color::from_rgb(0.05, 0.05, 0.05),
            pad_tool_ghost: Color::from_rgba(1.0, 1.0, 1.0, 0.55),
            hole_edge: Color::from_rgba(0.0, 0.0, 0.0, 0.85),
            renumber_dim: Color::from_rgba(0.5, 0.5, 0.5, 0.5),
            renumber_ink: Color::from_rgb(0.1, 0.1, 0.1),
            renumber_tag_fill: Color::from_rgba(1.0, 1.0, 0.92, 0.95),
            renumber_done: Color::from_rgb(0.15, 0.65, 0.3),
            pad_marker_fill: Color::from_rgb8(0xEC, 0xEA, 0xE5),
            pad_marker_edge: Color::from_rgb8(0x11, 0x12, 0x14),
            replica_badge_fill: Color::from_rgba(0.96, 0.62, 0.18, 0.95),
            replica_badge_edge: Color::from_rgba(0.0, 0.0, 0.0, 0.6),
            touch_lasso_line: Color::from_rgba(0.10, 0.55, 0.85, 1.00),
            select_fill: Color::from_rgba(0.30, 0.55, 0.90, 0.18),
            select_rect_edge: Color::from_rgba(0.50, 0.75, 1.00, 0.95),
            handle_fill: Color::from_rgba(0.20, 0.65, 0.95, 1.00),
            handle_edge_unsolved: Color::from_rgba(0.05, 0.30, 0.55, 1.0),
            loop_selected_plate: Color::from_rgba(0.30, 0.55, 0.92, 0.45),
            loop_idle_plate: Color::from_rgba(0.55, 0.75, 0.98, 0.18),
            selection_orange: Color::from_rgb(1.00, 0.45, 0.05),
            snap_glyph: Color::from_rgba(0.10, 0.60, 0.90, 1.00),
            tool_ghost: Color::from_rgba(0.40, 0.70, 1.00, 0.85),
            pill_focus_plate: Color::from_rgba(0.10, 0.20, 0.34, 0.95),
            pill_focus_edge: Color::from_rgba(0.40, 0.70, 1.00, 0.95),
            pill_focus_text: Color::from_rgba(1.00, 1.00, 1.00, 1.0),
            pill_plate: Color::from_rgba(0.20, 0.22, 0.26, 0.92),
            pill_edge: Color::from_rgba(0.10, 0.12, 0.15, 1.0),
            pill_text: Color::from_rgba(0.95, 0.95, 0.97, 1.0),
            buffer_plate: Color::from_rgba(0.05, 0.07, 0.10, 0.85),
            sketch_under: Color::from_rgb8(0xA9, 0xC2, 0xFF),
            sketch_full: Color::from_rgb8(0x7F, 0xD1, 0xA0),
            sketch_over: Color::from_rgb8(0xF2, 0xA0, 0x93),
            sketch_grey: Color::from_rgb8(0x8B, 0x8D, 0x93),
            sketch_centerline: Color::from_rgb8(0xC9, 0xA1, 0x3B),
            sketch_selection: Color::from_rgb8(0xE0, 0x86, 0x5C),
            sketch_dof_arrow: Color::from_rgb8(0x1A, 0x99, 0xE6),
            sketch_label: Color::from_rgb8(0xCF, 0xD1, 0xD6),
            sketch_dimension: Color::from_rgb8(0x7C, 0x7F, 0x86),
            sketch_reference: Color::from_rgb8(0xC9, 0xA0, 0xFF),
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

            // Footprint editor canvas (#3567).
            assert_eq!(ink.board_grid, Color::from_rgb(0.32, 0.36, 0.55));
            assert_eq!(ink.board_origin, Color::from_rgb8(0xD1, 0x6B, 0xA5));
            assert_eq!(ink.origin_cross, Color::from_rgba(1.0, 0.95, 0.30, 0.85));
            assert_eq!(ink.guide_line, Color::from_rgba(0.30, 0.85, 0.95, 0.55));
            assert_eq!(ink.cursor_mark, Color::from_rgba(0.94, 0.94, 0.94, 0.95));
            assert_eq!(ink.cursor_frame, Color::from_rgba(0.55, 0.76, 1.0, 1.0));
            assert_eq!(ink.cursor_halo, Color::from_rgba(0.0, 0.0, 0.0, 0.75));
            assert_eq!(ink.pad_ghost_fill, Color::from_rgb(0.85, 0.20, 0.20));
            assert_eq!(ink.pad_ghost_fill_paused, Color::from_rgb(0.55, 0.55, 0.55));
            assert_eq!(ink.pad_ghost_stroke, Color::from_rgb(1.0, 1.0, 1.0));
            assert_eq!(
                ink.pad_ghost_stroke_paused,
                Color::from_rgb(0.40, 0.40, 0.40)
            );
            assert_eq!(ink.pad_ghost_hole, Color::from_rgba(0.05, 0.05, 0.05, 0.95));
            assert_eq!(
                ink.pad_ghost_hole_paused,
                Color::from_rgba(0.10, 0.10, 0.10, 0.85)
            );
            assert_eq!(
                ink.via_ghost_copper,
                Color::from_rgba(0.20, 0.75, 0.40, 0.85)
            );
            assert_eq!(
                ink.via_ghost_outline,
                Color::from_rgba(0.10, 0.95, 0.50, 1.0)
            );
            assert_eq!(ink.pad_number, Color::from_rgb(0.05, 0.05, 0.05));
            assert_eq!(ink.pad_tool_ghost, Color::from_rgba(1.0, 1.0, 1.0, 0.55));
            assert_eq!(ink.hole_edge, Color::from_rgba(0.0, 0.0, 0.0, 0.85));
            assert_eq!(ink.renumber_dim, Color::from_rgba(0.5, 0.5, 0.5, 0.5));
            assert_eq!(ink.renumber_ink, Color::from_rgb(0.1, 0.1, 0.1));
            assert_eq!(
                ink.renumber_tag_fill,
                Color::from_rgba(1.0, 1.0, 0.92, 0.95)
            );
            assert_eq!(ink.renumber_done, Color::from_rgb(0.15, 0.65, 0.3));
            assert_eq!(ink.pad_marker_fill, Color::from_rgb8(0xEC, 0xEA, 0xE5));
            assert_eq!(ink.pad_marker_edge, Color::from_rgb8(0x11, 0x12, 0x14));
            assert_eq!(
                ink.replica_badge_fill,
                Color::from_rgba(0.96, 0.62, 0.18, 0.95)
            );
            assert_eq!(ink.replica_badge_edge, Color::from_rgba(0.0, 0.0, 0.0, 0.6));
            assert_eq!(
                ink.touch_lasso_line,
                Color::from_rgba(0.10, 0.55, 0.85, 1.00)
            );
            assert_eq!(ink.select_fill, Color::from_rgba(0.30, 0.55, 0.90, 0.18));
            assert_eq!(
                ink.select_rect_edge,
                Color::from_rgba(0.50, 0.75, 1.00, 0.95)
            );
            assert_eq!(ink.handle_fill, Color::from_rgba(0.20, 0.65, 0.95, 1.00));
            assert_eq!(
                ink.handle_edge_unsolved,
                Color::from_rgba(0.05, 0.30, 0.55, 1.0)
            );
            assert_eq!(
                ink.loop_selected_plate,
                Color::from_rgba(0.30, 0.55, 0.92, 0.45)
            );
            assert_eq!(
                ink.loop_idle_plate,
                Color::from_rgba(0.55, 0.75, 0.98, 0.18)
            );
            assert_eq!(ink.selection_orange, Color::from_rgb(1.00, 0.45, 0.05));
            assert_eq!(ink.snap_glyph, Color::from_rgba(0.10, 0.60, 0.90, 1.00));
            assert_eq!(ink.tool_ghost, Color::from_rgba(0.40, 0.70, 1.00, 0.85));
            assert_eq!(
                ink.pill_focus_plate,
                Color::from_rgba(0.10, 0.20, 0.34, 0.95)
            );
            assert_eq!(
                ink.pill_focus_edge,
                Color::from_rgba(0.40, 0.70, 1.00, 0.95)
            );
            assert_eq!(ink.pill_focus_text, Color::from_rgba(1.00, 1.00, 1.00, 1.0));
            assert_eq!(ink.pill_plate, Color::from_rgba(0.20, 0.22, 0.26, 0.92));
            assert_eq!(ink.pill_edge, Color::from_rgba(0.10, 0.12, 0.15, 1.0));
            assert_eq!(ink.pill_text, Color::from_rgba(0.95, 0.95, 0.97, 1.0));
            assert_eq!(ink.buffer_plate, Color::from_rgba(0.05, 0.07, 0.10, 0.85));
            assert_eq!(ink.sketch_under, Color::from_rgb8(0xA9, 0xC2, 0xFF));
            assert_eq!(ink.sketch_full, Color::from_rgb8(0x7F, 0xD1, 0xA0));
            assert_eq!(ink.sketch_over, Color::from_rgb8(0xF2, 0xA0, 0x93));
            assert_eq!(ink.sketch_grey, Color::from_rgb8(0x8B, 0x8D, 0x93));
            assert_eq!(ink.sketch_centerline, Color::from_rgb8(0xC9, 0xA1, 0x3B));
            assert_eq!(ink.sketch_selection, Color::from_rgb8(0xE0, 0x86, 0x5C));
            assert_eq!(ink.sketch_dof_arrow, Color::from_rgb8(0x1A, 0x99, 0xE6));
            assert_eq!(ink.sketch_label, Color::from_rgb8(0xCF, 0xD1, 0xD6));
            assert_eq!(ink.sketch_dimension, Color::from_rgb8(0x7C, 0x7F, 0x86));
            assert_eq!(ink.sketch_reference, Color::from_rgb8(0xC9, 0xA0, 0xFF));
        }
    }
}
