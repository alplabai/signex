//! The pins of a symbol: a new one, a new row of the Pin table, a removal,
//! and the length one can store.

use std::collections::BTreeSet;

use signex_library::{Symbol, SymbolPin};

use super::PartView;

/// Default new-pin layout: place new pins to the right of the body.
pub(crate) const DEFAULT_PIN_LENGTH_MM: f64 = 2.54;

/// The shortest pin, smallest radius and smallest text size a symbol stores.
pub(crate) const MIN_SYMBOL_LENGTH_MM: f64 = 0.1;

/// The pitch of rows added from the table, one grid step below the lowest
/// pin.
const ROW_PITCH_MM: f64 = 2.54;

/// Whether a pin can store the length `mm` (#2792): the Properties field, the
/// Pin table and `edit_symbol_pins` ask here.
pub(crate) fn pin_length_ok(mm: f64) -> bool {
    mm.is_finite() && mm >= MIN_SYMBOL_LENGTH_MM
}

/// Add a pin at the given canvas coordinates and return its index in
/// `Symbol::pins`. Auto-assigns the next free numeric pin number and
/// scopes it to the editor's active sub-part and body (`view`).
pub fn add_pin(sym: &mut Symbol, x: f64, y: f64, view: PartView) -> usize {
    let next_num = next_pin_number(sym);
    let mut pin = SymbolPin::new(next_num.clone(), format!("PIN{next_num}"));
    pin.position = [x, y];
    pin.length = DEFAULT_PIN_LENGTH_MM;
    pin.part_number = view.part;
    pin.body_style = view.body_tag();
    sym.pins.push(pin);
    sym.pins.len() - 1
}

/// Pick the next integer pin number — one above the highest numeric
/// pin number, or `"1"` if no numeric pins exist.
fn next_pin_number(sym: &Symbol) -> String {
    let highest = sym
        .pins
        .iter()
        .filter_map(|p| p.number.parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    (highest + 1).to_string()
}

/// Where a pin added from the table goes: one pitch below the lowest pin,
/// in its column; the origin for a symbol with no pins.
fn next_row_position(sym: &Symbol) -> [f64; 2] {
    sym.pins
        .iter()
        .map(|p| p.position)
        .min_by(|a, b| a[1].total_cmp(&b[1]))
        .map_or([0.0, 0.0], |[x, y]| [x, y - ROW_PITCH_MM])
}

/// `+ Pin` in the table: a pin as the Add Pin tool places it (the next
/// number, the shown part and body), below the lowest pin. Its index.
pub fn add_table_pin(sym: &mut Symbol, view: PartView) -> usize {
    let [x, y] = next_row_position(sym);
    add_pin(sym, x, y, view)
}

/// Delete the pins at `rows`. Whether any went.
pub fn remove_pins(sym: &mut Symbol, rows: &BTreeSet<usize>) -> bool {
    let before = sym.pins.len();
    let mut idx = 0;
    sym.pins.retain(|_| {
        let keep = !rows.contains(&idx);
        idx += 1;
        keep
    });
    sym.pins.len() != before
}

#[cfg(test)]
#[path = "pins_tests.rs"]
mod tests;
