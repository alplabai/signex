//! The Pin table tab's edits of the symbol (mockup row 122b) that need the
//! tab or the selection: Apply to selected, and the selection a delete or a
//! paste drops. The new row, Delete selected and Apply paste are the pure
//! edits of `crate::app::symbol_edit`. Each runs on the symbol as the
//! caller's one undo step.

use std::collections::BTreeSet;

use signex_library::Symbol;

use super::SymbolSelection;
use super::pin_table_ui::BulkEdit;

/// Drop a selection that names pins by index: after a delete or a paste
/// the indices may name other pins.
pub fn drop_pin_selection(selected: &mut Option<SymbolSelection>) {
    if matches!(
        selected,
        Some(SymbolSelection::Pin(_) | SymbolSelection::Multiple { .. } | SymbolSelection::All)
    ) {
        *selected = None;
    }
}

/// Write the set fields of `bulk` to the pins at `rows`; `length` is the
/// bulk length already checked by the caller. A part that is not a whole
/// number keeps each pin's part.
pub fn apply_bulk(
    sym: &mut Symbol,
    rows: &BTreeSet<usize>,
    bulk: &BulkEdit,
    length: Option<f64>,
) -> bool {
    let part = bulk.part.trim().parse::<u8>().ok();
    let mut touched = false;
    for idx in rows {
        let Some(pin) = sym.pins.get_mut(*idx) else {
            continue;
        };
        touched = true;
        if let Some(electrical) = bulk.electrical {
            pin.electrical = electrical;
        }
        if let Some(part) = part {
            pin.part_number = part;
        }
        if let Some(length) = length {
            pin.length = length;
        }
        if let Some(orientation) = bulk.orientation {
            pin.orientation = orientation;
        }
        if let Some(hidden) = bulk.hidden {
            pin.hidden = hidden;
        }
    }
    touched
}

#[cfg(test)]
#[path = "pin_table_edit_tests.rs"]
mod tests;
