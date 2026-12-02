//! The Graphite component kit, in two layers, both built from theme tokens
//! only. Lengths live in [`metrics`]; colours, radii and the spacing scale
//! come from `ThemeTokens`, `Radii` and `Spacing`.
//!
//! Leaf elements: [`button`], [`card`], [`chip`], [`divider`],
//! [`field_row`], [`inset`], [`key_cap`], [`pane_scroll`], [`search_field`],
//! [`stat_tile`], [`table_header`], [`tooltip`], [`unit_field`] and the
//! [`dialog_footer`].
//!
//! Structure: [`panel`], [`section`], [`property_grid`], [`list_panel`] with
//! its [`table`] and [`empty_state`], [`tile_grid`], and the one modal
//! ([`modal`], with [`dialog`] and [`confirm`] built on it). A surface
//! describes its content as data (sections, rows, actions) and the kit draws
//! it; the widgets hold no state, so a section's collapsed flag or a tab's
//! selection lives in the model and comes in as an argument.
//!
//! `scripts/check_style_ratchet.sh` counts what is still hand-written.

pub mod button;
pub mod card;
pub mod chip;
pub mod confirm;
pub mod dialog;
pub mod dialog_footer;
pub mod divider;
pub mod dot;
pub mod empty_state;
pub mod field_row;
pub mod glyph_button;
pub mod icon_button;
pub mod inset;
pub mod key_cap;
pub mod list_panel;
pub mod metrics;
pub mod modal;
pub mod pane_scroll;
pub mod panel;
pub mod property_grid;
pub mod search_field;
pub mod section;
pub mod section_header;
pub mod stat_tile;
pub mod table;
pub mod table_header;
pub mod tile_grid;
pub mod tooltip;
pub mod unit_field;

pub use button::{ButtonSize, danger, ghost, link, primary, secondary, small};
pub use card::card;
pub use chip::{chip, plain_chip};
pub use confirm::{Choice, Confirm, confirm};
pub use dialog::{Dialog, dialog, dialog_card};
<<<<<<< HEAD
pub use dialog_footer::{FooterAction, FooterKind, dialog_footer, dialog_footer_with};
pub use empty_state::{EmptyState, empty_state};
pub use field_row::{field_line, field_row};
pub use glyph_button::{GlyphButtonKind, glyph_button};
=======
pub use dialog_footer::{FooterAction, FooterKind, dialog_footer};
pub use dot::dot;
pub use empty_state::{EmptyState, empty_state};
pub use field_row::{field_line, field_row};
>>>>>>> batch/la1-u6
pub use icon_button::icon_button;
pub use key_cap::key_cap;
pub use list_panel::{ListPanel, list_panel};
pub use modal::{ModalKeys, ModalSize, ModalSpec, modal, modal_card};
pub use pane_scroll::{pane_scroll, pane_scroll_both};
pub use panel::{Panel, PanelSearch, PanelTab, panel};
pub use property_grid::{PropertyRow, PropertyValue, property_grid};
pub use search_field::search_field;
pub use section::{Section, section};
pub use stat_tile::{stat_tile, stat_tile_sized};
pub use table::{TableColumn, TableRow, table};
pub use table_header::{table_header, table_header_flush, table_header_sized};
pub use tile_grid::{Tile, tile_grid};
pub use tooltip::tooltip;
pub use unit_field::unit_field;
