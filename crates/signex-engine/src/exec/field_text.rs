//! `Command::SetSymbolFieldText`: show, hide, move or restyle the text of one
//! parameter of a part on the sheet (#4070). One undo step; a missing part,
//! a parameter the part does not have or an unchanged text records nothing.
//! `Command::SetSymbolTextProp` does the same for the designator and value
//! texts; a power port's text stays fixed to the port.

use signex_types::schematic::{SymbolFieldText, TextProp};

use crate::*;

/// Whether `text` may be stored: `Err` for a non-finite number, `Ok(false)`
/// for a size of zero or less, which is no change.
fn storable(text: &TextProp) -> Result<bool, EngineError> {
    let numbers = [
        text.position.x,
        text.position.y,
        text.rotation,
        text.font_size,
    ];
    if numbers.iter().any(|n| !n.is_finite()) {
        return Err(EngineError::NonFiniteCoordinate);
    }
    Ok(text.font_size > 0.0)
}

impl Engine {
    pub(super) fn set_symbol_field_text(
        &mut self,
        before: SchematicSheet,
        symbol_id: uuid::Uuid,
        name: String,
        text: Option<SymbolFieldText>,
    ) -> Result<CommandResult, EngineError> {
        let text = text.map(|mut text| {
            text.name.clone_from(&name);
            text
        });
        if let Some(text) = &text
            && !storable(&text.text)?
        {
            return Ok(CommandResult::unchanged());
        }
        let Some(symbol) = self
            .document
            .symbols
            .iter_mut()
            .find(|s| s.uuid == symbol_id)
        else {
            return Ok(CommandResult::unchanged());
        };
        let has_parameter = signex_types::part_fields::part_field_text(symbol, &name).is_some();
        if text.is_some() && !has_parameter {
            return Ok(CommandResult::unchanged());
        }
        if !symbol.set_field_text(&name, text) {
            return Ok(CommandResult::unchanged());
        }
        Ok(self.record_symbol_text_edit(before))
    }

    pub(super) fn set_symbol_text_prop(
        &mut self,
        before: SchematicSheet,
        symbol_id: uuid::Uuid,
        field: SymbolTextField,
        text: TextProp,
    ) -> Result<CommandResult, EngineError> {
        if !storable(&text)? {
            return Ok(CommandResult::unchanged());
        }
        let Some(symbol) = self
            .document
            .symbols
            .iter_mut()
            .find(|s| s.uuid == symbol_id && !s.is_power)
        else {
            return Ok(CommandResult::unchanged());
        };
        let slot = match field {
            SymbolTextField::Reference => &mut symbol.ref_text,
            SymbolTextField::Value => &mut symbol.val_text,
        };
        if slot.as_ref() == Some(&text) {
            return Ok(CommandResult::unchanged());
        }
        *slot = Some(text);
        Ok(self.record_symbol_text_edit(before))
    }

    /// `Command::RenameSymbolField`: the value and the text move together.
    pub(super) fn rename_symbol_field(
        &mut self,
        before: SchematicSheet,
        symbol_id: uuid::Uuid,
        from: &str,
        to: &str,
    ) -> Result<CommandResult, EngineError> {
        let to = to.trim();
        let reserved = crate::is_reserved_symbol_key(from) || crate::is_reserved_symbol_key(to);
        if from == to || to.is_empty() || reserved {
            return Ok(CommandResult::unchanged());
        }
        let Some(symbol) = (self.document.symbols.iter_mut()).find(|s| s.uuid == symbol_id) else {
            return Ok(CommandResult::unchanged());
        };
        if symbol.fields.contains_key(to) {
            return Ok(CommandResult::unchanged());
        }
        let Some(value) = symbol.fields.remove(from) else {
            return Ok(CommandResult::unchanged());
        };
        symbol.fields.insert(to.to_string(), value);
        // A stale text of a parameter the part did not have gives way.
        symbol.set_field_text(to, None);
        symbol.rename_field_text(from, to);
        Ok(self.record_symbol_text_edit(before))
    }

    /// Properties rows of the parameter text `id` selected on its own, as
    /// the value field lists its own (`selection.rs`).
    pub(crate) fn param_text_info(&self, id: uuid::Uuid) -> Option<Vec<(String, String)>> {
        use crate::selection::info_keys;
        let (symbol, field) = self.document.field_text_by_id(id)?;
        let prop = &field.text;
        let stored = signex_types::part_fields::part_field_text(symbol, &field.name);
        // The words as stored, behind `Name: ` when it shows its name.
        let value = field.drawn_words(stored.unwrap_or_default());
        let yes_no = |on: bool| if on { "Yes" } else { "No" }.to_string();
        let mut info = vec![
            ("Type".to_string(), "Parameter Field".to_string()),
            ("Parameter".to_string(), field.name.clone()),
            (info_keys::TEXT.to_string(), value),
            (
                "Position".to_string(),
                format!(
                    "{:.2}, {:.2} mm",
                    prop.position.x,
                    self.document.page_y(prop.position.y)
                ),
            ),
            (
                "Rotation".to_string(),
                format!(
                    "{:.0}°",
                    (symbol.rotation + prop.rotation).rem_euclid(360.0)
                ),
            ),
            (
                "Text Size".to_string(),
                crate::selection::text_size_pt(prop.font_size),
            ),
        ];
        if let Some(family) = &prop.font_family {
            info.push(("Font Family".to_string(), family.clone()));
        }
        crate::selection::push_text_style(&mut info, prop.style);
        info.extend([
            (
                info_keys::JUSTIFY_H.to_string(),
                crate::selection::h_align_label(prop.justify_h).to_string(),
            ),
            (
                info_keys::JUSTIFY_V.to_string(),
                crate::selection::v_align_label(prop.justify_v).to_string(),
            ),
            ("Visible".to_string(), yes_no(!prop.hidden)),
            ("Show Name".to_string(), yes_no(field.show_name)),
        ]);
        Some(info)
    }

    /// Record a part text edit as one undo step.
    fn record_symbol_text_edit(&mut self, before: SchematicSheet) -> CommandResult {
        let patch_pair = PatchPair {
            semantic: SemanticPatch::SymbolFieldsUpdated,
            document: DocumentPatch::SYMBOLS,
        };
        self.record_history(before, patch_pair);
        CommandResult::changed(patch_pair)
    }
}
