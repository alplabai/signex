//! A part parameter's text on the sheet (#4070): the Properties eye of a
//! Parameters row shows or hides it as one engine edit and one undo step. A
//! text shown again comes back where it was; a first one is placed under the
//! part's lowest text (`Symbol::new_field_text`).

use signex_engine::Command;
use signex_types::schematic::{SelectedItem, SelectedKind, Symbol, SymbolFieldText};
use uuid::Uuid;

use super::PlacedRefusal;
use crate::app::Signex;

/// The text of `name` on `symbol` with `shown` applied: its own when it has
/// one, else a new one with the id `id`.
pub(crate) fn shown_field_text(
    symbol: &Symbol,
    name: &str,
    shown: bool,
    id: Uuid,
) -> SymbolFieldText {
    let mut text = symbol
        .field_text(name)
        .cloned()
        .unwrap_or_else(|| symbol.new_field_text(name, id));
    text.text.hidden = !shown;
    text
}

/// Show or hide the text of the parameter `name` of the part `item`.
pub(crate) fn set_parameter_shown(
    app: &mut Signex,
    item: SelectedItem,
    name: &str,
    shown: bool,
) -> Result<(), PlacedRefusal> {
    if item.kind != SelectedKind::Symbol {
        return Err(PlacedRefusal::new("only a placed part has parameters"));
    }
    let engine = app
        .document_state
        .edit_engine()
        .ok_or_else(|| PlacedRefusal::new("no schematic is open"))?;
    let symbol = engine
        .document()
        .symbols
        .iter()
        .find(|s| s.uuid == item.uuid)
        .ok_or_else(|| PlacedRefusal::new("the part is no longer on this sheet"))?;
    let text = shown_field_text(symbol, name, shown, crate::app::engine_ids::next_app_id());
    app.apply_placed_edit(Command::SetSymbolFieldText {
        symbol_id: item.uuid,
        name: name.to_string(),
        text: Some(text),
    })
}

#[cfg(test)]
#[path = "field_text_tests.rs"]
mod tests;
