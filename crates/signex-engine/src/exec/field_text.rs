//! `Command::SetSymbolFieldText`: show, hide, move or restyle the text of one
//! parameter of a part on the sheet (#4070). One undo step; a missing part,
//! a parameter the part does not have or an unchanged text records nothing.

use signex_types::schematic::SymbolFieldText;

use crate::*;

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
        if let Some(text) = &text {
            let t = &text.text;
            let numbers = [t.position.x, t.position.y, t.rotation, t.font_size];
            if numbers.iter().any(|n| !n.is_finite()) {
                return Err(EngineError::NonFiniteCoordinate);
            }
            if t.font_size <= 0.0 {
                return Ok(CommandResult::unchanged());
            }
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
        let patch_pair = PatchPair {
            semantic: SemanticPatch::SymbolFieldsUpdated,
            document: DocumentPatch::SYMBOLS,
        };
        self.record_history(before, patch_pair);
        Ok(CommandResult::changed(patch_pair))
    }
}
