//! The Graphite component kit, in two layers, both built from theme tokens
//! only. Lengths live in [`metrics`]; colours, radii and the spacing scale
//! come from `ThemeTokens`, `Radii` and `Spacing`.
//!
//! Leaf elements: [`button`], [`callout`], [`card`], [`check_pip`],
//! [`chip`], `bar_dropdown` (an Active Bar dropdown placed by its laid-out
//! width), [`divider`], [`field_row`], [`form`], [`inline_confirm`] (a
//! page's Cancel / confirm question in its own flow), [`inset`], [`key_cap`],
//! [`menu`] (a menu card with section heads and a cascade row),
//! [`squiggle`] (a wavy underline under a column of code), [`code_field`]
//! (line-numbered code with its error marked) and [`error_line`],
//! [`pane_scroll`], [`search_field`], [`stat_tile`], [`surface`],
//! [`table_header`], [`tooltip`], [`unit_field`], the [`dialog_footer`]
//! (plain or a band) and the [`dialog_header`].
//!
//! Structure: [`panel`], [`section`], [`property_grid`], [`list_panel`] with
//! its [`table`] and [`empty_state`], [`tile_grid`], a dialog's
//! [`list_box`] and [`preview_frame`], and the one modal ([`modal`], with
//! [`dialog`] and [`confirm`] built on it, its chrome summed by
//! [`modal::ModalChrome`]). A surface
//! describes its content as data (sections, rows, actions) and the kit draws
//! it; the widgets hold no state, so a section's collapsed flag or a tab's
//! selection lives in the model and comes in as an argument.
//!
//! `scripts/check_style_ratchet.sh` counts what is still hand-written.

pub(crate) mod bar_dropdown;
pub mod bar_faces;
pub mod browser_faces;
pub mod button;
pub mod button_faces;
pub mod callout;
pub mod canvas_ink;
pub(crate) mod canvas_legend;
pub mod card;
pub mod check_pip;
pub mod chip;
pub mod chrome_faces;
pub mod code_field;
pub mod confirm;
pub mod dialog;
pub mod dialog_footer;
pub mod dialog_header;
pub mod divider;
pub mod dot;
pub mod dropdown;
pub mod editor_faces;
pub mod empty_state;
pub(crate) mod entry_field;
pub mod error_line;
pub mod field_row;
pub mod form;
pub mod form_face;
pub mod frame;
pub mod glyph_button;
pub mod held_faces;
pub mod icon_button;
pub mod inline_confirm;
pub mod inset;
pub mod key_cap;
pub mod layer_faces;
pub mod library_faces;
pub mod list_box;
pub mod list_panel;
pub(crate) mod list_row;
pub mod menu;
pub mod metrics;
pub mod modal;
pub mod note_face;
pub mod off_sheet_ink;
pub mod outline_chip;
pub mod pane_head;
pub mod pane_scroll;
pub mod panel;
pub mod panel_faces;
pub mod prefs_faces;
pub mod preview_frame;
pub mod property_grid;
pub mod route_drawing;
pub mod row_button;
pub mod rule_card;
pub mod search_field;
pub mod section;
pub mod section_header;
pub mod segmented;
pub mod small_panel;
pub mod squiggle;
pub(crate) mod star_toggle;
pub mod stat_tile;
pub mod surface;
pub mod svg_glyph;
pub mod swatch;
pub mod tab_faces;
pub mod table;
pub mod table_header;
pub mod tile_grid;
pub mod toggle_row;
pub mod tooltip;
pub mod unit_field;
pub mod view_faces;

pub use button::{ButtonSize, danger, ghost, link, primary, secondary, small};
pub use callout::callout;
pub use card::card;
pub use check_pip::{PipMark, check_pip};
pub use chip::{chip, icon_chip, plain_chip};
pub use code_field::{CodeField, code_field};
pub use confirm::{Choice, Confirm, confirm};
pub use dialog::{Dialog, dialog, dialog_card};
pub use dialog_footer::{
    FooterAction, FooterKind, band_footer, band_footer_actions, dialog_footer, dialog_footer_with,
};
pub use dot::dot;
pub use dropdown::{DropdownItem, DropdownMenu, dropdown_menu};
pub use empty_state::{EmptyState, empty_state};
pub use error_line::error_line;
pub use field_row::{
    LabelColumn, field_line, field_line_in, field_row, property_row, property_row_in,
    property_row_padded,
};
pub use glyph_button::{GlyphButtonKind, glyph_button};
pub use icon_button::{
    FieldIconSize, field_icon_button, field_icon_ink, icon_button, icon_button_of,
};
pub use inline_confirm::{InlineConfirm, inline_confirm};
pub use key_cap::key_cap;
pub use list_box::list_box;
pub use list_panel::{ListPanel, list_panel};
pub use menu::{MenuItem, menu, menu_height};
pub use modal::{
    ModalChrome, ModalKeys, ModalSize, ModalSpec, fit_to_window, modal, modal_card, modal_height,
};
pub use outline_chip::outline_chip;
pub use pane_scroll::{capped_scroll, pane_scroll, pane_scroll_both};
pub use panel::{
    Panel, PanelBody, PanelSearch, PanelTab, PanelTabs, TabsEdge, panel, window_close,
};
pub use preview_frame::preview_frame;
pub use property_grid::{PropertyRow, PropertyValue, property_grid, property_grid_in};
pub use route_drawing::{
    RULE_OPENING_MM, RouteTopSpec, SectionCopper, SectionLinks, SectionProtection, ViaSectionSpec,
    drawing_text, route_top_view, section_geometry, top_geometry, via_section, via_section_linked,
};
pub use rule_card::{RuleCard, rule_card};
pub use search_field::{SearchLook, search_field, search_field_enabled, search_field_in};
pub use section::{Section, section, section_in};
pub use segmented::{Segment, segmented};
pub use squiggle::squiggle;
pub use stat_tile::{Compact, Tone, compact_height, compact_tile, stat_tile, stat_tile_sized};
pub use svg_glyph::svg_glyph;
pub use table::{
    ChevronSpec, HeaderLook, HeaderStyle, PinnedSection, PinnedTable, RowFace, RowHeight, RowRules,
    TableCell, TableColumn, TableEmpty, TableHeader, TableRow, TableSpec, pinned_table,
    row_chevron, row_chevron_with, table, table_header_band, table_header_band_in, table_rule,
    table_with,
};
pub use table_header::{table_header, table_header_flush, table_header_sized};
pub use tile_grid::{Tile, cell_grid, tile_grid};
pub use toggle_row::{ToggleRow, toggle_row};
pub use tooltip::tooltip;
pub use unit_field::{FieldExtras, unit_field, unit_field_with};
