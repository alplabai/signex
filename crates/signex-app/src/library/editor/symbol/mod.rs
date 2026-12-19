//! Symbol editor module — submodule re-exports only.
//!
//! Symbol editing happens via the standalone `.snxsym` document
//! editor in [`crate::library::editor::standalone`], which re-uses
//! [`canvas`] / [`state`] verbatim.

pub mod active_bar;
pub mod canvas;
pub mod context_menu;
pub mod move_by_modal;
#[cfg(test)]
mod resize_tests;
pub mod state;
pub(crate) mod status;
#[cfg(test)]
pub(crate) mod test_support;
pub(crate) mod updates;

/// Fit the symbol editor camera to a viewport; the document layer calls it
/// when it opens a symbol.
pub(crate) use updates::fit_to_viewport;
pub(crate) use updates::{
    apply_symbol_primitive_edit, new_unstorable_pin_text, pin_text_refused, refuse_pin_text,
    refuse_read_only,
};

/// The tool a person arms, which the commands' tests compare against.
#[cfg(test)]
pub(crate) use canvas::SymbolTool;
/// Place a curve shape as the tool's last click does (#2838): the
/// `symbol_draw_*` commands' commit.
pub(crate) use updates::place_shape;

/// The Snap ▾ targets the editor document keeps for the session (#3506).
pub use state::SymbolSnapTargets;
/// The Properties panel's state and messages for a symbol editor (mockup
/// rows 122 and 123), and the rectangle Width / Height rule its form and the graphic
/// edit share: the slice's surface for the panel and the dock handler.
pub use state::{
    BodyScope, BodyScopeRow, PartChip, PartStep, SymActiveBarMenu, SymbolPropsMsg, SymbolPropsTab,
    SymbolPropsUi, SymbolSelection, rect_end_for_extent, rect_extent,
};
/// The selection the undo history keeps beside each symbol snapshot, and the
/// field key it names: Undo and Redo restore the selection.
pub use state::{FieldKey, SymbolSelectionHistory, SymbolSelectionRecord};
/// The rows `edit_symbol_pins` sets and pastes (#2817), read and applied
/// by the same rules as the Pin table tab.
pub use state::{
    PartView, PinRow, PinRowChange, RowsApplied, apply_rows, comma_lengths, electrical_id,
    orientation_id, parse_paste_fields, parse_paste_mode, parse_pin_rows, read_mapped,
    unescape_paste,
};
/// The Pin table document tab's state, messages and edits (mockup row 122b).
pub use state::{
    PasteDraft, PasteField, PasteMode, PinTableMsg, PinTableUi, add_table_pin, apply_bulk,
    apply_paste, drop_pin_selection, parse_mm, paste_preview, remove_pins,
};
