//! A part parameter's text on the sheet (#4070): the Properties eye of a
//! Parameters row shows or hides it as one engine edit and one undo step. A
//! text shown again comes back where it was; a first one is placed under the
//! part's lowest text (`Symbol::new_field_text`).

use signex_engine::Command;
use signex_types::schematic::{SelectedItem, SelectedKind, Symbol, SymbolFieldText, TextStyle};
use uuid::Uuid;

use super::PlacedRefusal;
use crate::app::Signex;
use crate::app::core::sheet_target::PartText;
use crate::app::state::commands::part_texts::{PartTextChange, part_text_command};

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

/// Set the font of the parameter text `text_id` (#4070), selected on its
/// own; `None` is the sheet's font. One engine edit and one undo step.
pub(crate) fn set_parameter_font(
    app: &mut Signex,
    text_id: Uuid,
    family: Option<String>,
) -> Result<(), PlacedRefusal> {
    let engine = app
        .document_state
        .edit_engine()
        .ok_or_else(|| PlacedRefusal::new("no schematic is open"))?;
    let (symbol, field) = engine
        .document()
        .field_text_by_id(text_id)
        .ok_or_else(|| PlacedRefusal::new("the text is no longer on this sheet"))?;
    let mut text = field.clone();
    text.text.font_family = family.filter(|f| !f.trim().is_empty());
    let command = Command::SetSymbolFieldText {
        symbol_id: symbol.uuid,
        name: text.name.clone(),
        text: Some(text),
    };
    app.apply_placed_edit(command)
}

/// Set the bold and italic of the parameter text `text_id` (#4394), selected
/// on its own, as `set_part_text` writes them: one engine edit and one undo
/// step, refused as it refuses them.
pub(crate) fn set_parameter_style(
    app: &mut Signex,
    text_id: Uuid,
    style: TextStyle,
) -> Result<(), PlacedRefusal> {
    let engine = app
        .document_state
        .edit_engine()
        .ok_or_else(|| PlacedRefusal::new("no schematic is open"))?;
    let (symbol, field) = engine
        .document()
        .field_text_by_id(text_id)
        .ok_or_else(|| PlacedRefusal::new("the text is no longer on this sheet"))?;
    let change = PartTextChange {
        bold: Some(style.bold),
        italic: Some(style.italic),
        ..PartTextChange::default()
    };
    let which = PartText::Parameter(field.name.clone());
    let command =
        part_text_command(symbol, &which, &change, text_id).map_err(PlacedRefusal::new)?;
    app.apply_placed_edit(command)?;
    app.report_missing_fonts_for_active_document();
    Ok(())
}

#[cfg(test)]
#[path = "field_text_tests.rs"]
mod tests;
