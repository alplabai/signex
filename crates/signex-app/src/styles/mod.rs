//! Custom Iced styles matching Altium Designer's dark theme chrome.
//!
//! All style functions are token-aware factories that accept `&ThemeTokens`
//! and return closures. This ensures every UI component picks up theme
//! changes in real time. The faces themselves are built in
//! [`crate::kit::chrome_faces`]; the functions here delegate to them.

use iced::widget::container;
use iced::{Color, Theme};
use signex_types::theme::ThemeTokens;
use signex_widgets::button;

pub mod board_palette;
mod buttons;
mod dashed_outline;
mod dialog_buttons;
mod dialog_kit;
mod dialog_parts;
mod dialog_search;
mod dialog_shell;
pub mod disabled;
mod graphite;
pub mod metrics;
mod pixel_snap;
pub mod radii;
pub mod scrollbar;
pub mod selected_look;
pub mod tokens;
pub mod typography;

pub use crate::kit::button::{
    danger as danger_button, ghost as ghost_button, link as link_button, primary as primary_button,
    small as small_button,
};
pub use dashed_outline::dashed_frame;
pub use disabled::{DISABLED_OPACITY, dimmed, dimmed_button, read_only_field, read_only_row};
pub use graphite::{
    PillTone, card, chip_style, field, floating_shadow, key_cap, key_cap_of, pill, pill_colors,
    resize_handle_edge, section_label, tone_strip,
};
pub use metrics::ChromeMetrics;
pub(crate) use pixel_snap::pixel_snap;
pub use radii::Radii;
pub use scrollbar::{scrollbar_colors, scrollbar_style, thin_both, thin_scrollbar, thin_vertical};

pub use dialog_kit::{dense_band_footer_height, dialog_band_padding};

pub use buttons::{
    accent_button, hover_row, outline_button, subtle_button, subtle_button_with_rest,
};
pub use dialog_kit::{
    DialogButtonKind, dense_footer_height, dialog_body, dialog_button, dialog_button_width,
    dialog_footer,
    dialog_footer_band, dialog_footer_height, dialog_footer_inset, dialog_footer_split,
    dialog_hint, dialog_icon_button, dialog_list, dialog_message, dialog_section,
    primary_dialog_button,
};
pub(crate) use dialog_parts::medium_font;
pub use dialog_parts::{
    CalloutTone, dialog_callout, dialog_caption, dialog_field_label, dialog_head_row,
    dialog_inline_error, dialog_row, dialog_rows, dialog_section_label, dirty_dot, file_kind_icon,
    violet_pair,
};
pub use dialog_search::dialog_search_field;
pub use dialog_shell::{
    DIALOG_ICON_TILE, DIALOG_INTRO_EXTRA, DialogIcon, dialog_glyph, dialog_icon_tile, dialog_intro,
    dialog_intro_with, tinted_glyph,
};
pub use typography::{HAIRLINE, LINE_HEIGHT, Spacing, TypeScale, chrome_px};

/// Corner radius, in px, of buttons, badges and cards.
pub const RADIUS: f32 = 3.0;

#[cfg(test)]
mod graphite_tests;

#[cfg(test)]
mod selected_segment_tests;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod typography_tests;

// ─── Color conversion ─────────────────────────────────────────

/// Convert a signex-types Color to an iced Color.
#[inline]
pub fn ti(c: signex_types::theme::Color) -> Color {
    crate::kit::chrome_faces::paint::theme_color(c)
}

// ─── Container styles ─────────────────────────────────────────

/// Panel region (left/right/bottom docks)
pub fn panel_region(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    crate::kit::chrome_faces::strips::panel_region(tokens)
}

/// 1 px horizontal divider that sits between two strips of chrome —
/// used between the menu/Active-Bar row and the document tab strip
/// so the two zones read as separate UI bands.
pub fn chrome_separator(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    crate::kit::surface::fill(Some(ti(tokens.border)))
}

/// Toolbar / menu bar strip
pub fn toolbar_strip(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    crate::kit::chrome_faces::strips::toolbar_strip(tokens)
}

/// Modal header strip — same toolbar bg as `toolbar_strip` but with a
/// top-only rounded radius matching `MODAL_CORNER_RADIUS`. Without
/// this, the modal's outer 8 px rounded border is visually masked by
/// the header's own rectangular background filling into the corners
/// (iced's `Container::clip(true)` clips to the bounds rectangle, not
/// the rounded path).
pub fn modal_header_strip(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    crate::kit::chrome_faces::strips::modal_header_strip(tokens)
}

/// Modal footer strip — mirrors `modal_header_strip` for the bottom
/// of a modal: same toolbar bg, BL+BR rounded radius matching
/// `MODAL_CORNER_RADIUS`. Apply to the very bottom container of a
/// modal that's wider than the body padding (button rows, status
/// rows) so the rectangular bg doesn't paint into the modal's
/// rounded bottom corners.
pub fn modal_footer_strip(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    crate::kit::chrome_faces::strips::modal_footer_strip(tokens)
}

/// Active Bar strip (centered toolbar above canvas)
pub fn active_bar_strip(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    crate::kit::chrome_faces::strips::active_bar_strip(tokens)
}

/// Status bar at the bottom
pub fn status_bar(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    crate::kit::chrome_faces::strips::status_bar(tokens)
}

/// Tab bar background (dock region header)
pub fn tab_bar_strip(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    crate::kit::chrome_faces::strips::tab_bar_strip(tokens)
}

/// Resize handle between panels (thin draggable border)
pub fn resize_handle(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    crate::kit::surface::fill(Some(ti(tokens.border)))
}

/// Panel content area (inside the dock)
pub fn panel_content(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    crate::kit::chrome_faces::strips::panel_content(tokens)
}

/// Context menu / popup container (right-click menu, panel list)
pub fn context_menu(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    crate::kit::chrome_faces::strips::context_menu(tokens)
}

/// Corner radius shared by every modal card — sized to match the
/// Windows 11 OS-window rounding so the modal chrome reads as a
/// continuation of the app shell, not a separate panel.
pub const MODAL_CORNER_RADIUS: f32 = 8.0;

/// Marks the theme a dialog's own OS window is drawn with, so the dialog
/// surface there is flat (the window already is the frame): see
/// [`modal_card`]. The mark rides in the theme name; nothing else changes.
const DIALOG_WINDOW_MARK: &str = "\u{200B}dialog-window";

/// `base` as the theme of a dialog window. The window's own background is the
/// dialog surface (`paper`) of the active theme, so no strip of another colour
/// can show around the content.
pub fn dialog_window_theme(base: &Theme, paper: Color) -> Theme {
    let mut seed = base.seed();
    seed.background = paper;
    Theme::custom(format!("{base}{DIALOG_WINDOW_MARK}"), seed)
}

/// Whether `theme` is a dialog window's theme.
pub fn is_dialog_window(theme: &Theme) -> bool {
    theme.to_string().ends_with(DIALOG_WINDOW_MARK)
}

/// A dialog's surface: the rounded, bordered, shadowed card in the main
/// window, and a flat fill of the same colour inside its own OS window (no
/// second frame, no inset).
pub fn modal_card(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    crate::kit::chrome_faces::strips::modal_card_face(tokens)
}

/// The dock region a dragged floating panel would dock into if released now
/// (mockup row 8): `accent-soft` fill, a 2 px accent border, card corners.
pub fn dock_zone_highlight(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    // The dock drop zone keeps the copper wash (#3245 ruling 3); this is its
    // one delegate, called only by the dock overlay.
    // ast-grep-ignore: no-copper-wash
    crate::kit::chrome_faces::strips::dock_zone_highlight(tokens)
}

/// A dashed outline drawn on a canvas: iced's `Border` has no dash.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DashedOutline {
    pub color: Color,
    pub width: f32,
    pub radius: f32,
    /// Dash and gap lengths, in px.
    pub dash: [f32; 2],
}

/// The faint outline of a dock region a dragged floating panel could dock
/// into but would not now (mockup row 8): 1.5 px dashed `line-strong`, card corners.
pub fn dock_zone_outline(tokens: &ThemeTokens) -> DashedOutline {
    DashedOutline {
        color: tokens::resolve(tokens).line_strong,
        width: 1.5,
        radius: Radii::GRAPHITE.card,
        dash: [5.0, 4.0],
    }
}

/// The frame of a "not stored yet" / "more" fold (mockup `.later`): 1 px
/// dashed `line-strong`, button corners.
pub fn later_fold_outline(tokens: &ThemeTokens) -> DashedOutline {
    DashedOutline {
        color: tokens::resolve(tokens).line_strong,
        width: HAIRLINE,
        radius: Radii::GRAPHITE.button,
        dash: [3.0, 3.0],
    }
}

/// The frame of an empty-state or "not connected" card (mockup `border-style:
/// dashed`): 1 px dashed `line-strong`, card corners.
pub fn empty_card_outline(tokens: &ThemeTokens) -> DashedOutline {
    DashedOutline {
        radius: Radii::GRAPHITE.card,
        ..later_fold_outline(tokens)
    }
}

// ─── Button styles ────────────────────────────────────────────

pub fn dock_tab_container(
    tokens: &ThemeTokens,
    is_active: bool,
) -> impl Fn(&Theme) -> container::Style + 'static {
    crate::kit::chrome_faces::strips::dock_tab_container(tokens, is_active)
}

/// Rail tab button (collapsed dock) — rounded corners.
pub fn rail_tab(
    tokens: &ThemeTokens,
    is_active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    crate::kit::chrome_faces::strips::framed_rail_tab(tokens, is_active)
}

/// Menu item / popup list button — full-width hover highlight.
pub fn menu_item(
    tokens: &ThemeTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    crate::kit::chrome_faces::strips::menu_item_face(tokens)
}

/// Colours of every board view (PCB canvas, footprint editor, footprint
/// previews): the Graphite Dark canvas in both Graphite themes. The one
/// derivation of the board palette lives with the palette types in
/// `signex_widgets::board_palette`; only the chrome around a board view
/// follows the light/dark choice.
pub use signex_widgets::board_palette::board_canvas_colors;
