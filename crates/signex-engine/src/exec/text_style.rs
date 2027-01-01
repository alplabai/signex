//! `Command::SetTextStyle`: one text item's bold and italic (#4394), the
//! way `exec/font_family.rs` sets its family.

use super::sheet_text::{sheet_font_mut, stored_sheet_font};
use crate::*;
use signex_types::schematic::{SchematicSheet, TextStyle};

impl Engine {
    pub(super) fn set_text_style(
        &mut self,
        before: SchematicSheet,
        target: TextTarget,
        style: TextStyle,
    ) -> Result<CommandResult, EngineError> {
        let document_patch = match target {
            TextTarget::Label(_) => DocumentPatch::LABELS,
            TextTarget::TextNote(_) => DocumentPatch::TEXT_NOTES,
            TextTarget::SymbolReference(_) | TextTarget::SymbolValue(_) => DocumentPatch::SYMBOLS,
            TextTarget::SheetName(_) | TextTarget::SheetFileName(_) | TextTarget::SheetEntry(_) => {
                DocumentPatch::CHILD_SHEETS
            }
        };
        let Some(slot) = style_slot(&mut self.document, target)? else {
            return Ok(CommandResult::unchanged());
        };
        if *slot == style {
            return Ok(CommandResult::unchanged());
        }
        *slot = style;

        let patch_pair = PatchPair {
            semantic: SemanticPatch::StyleUpdated,
            document: document_patch,
        };
        self.record_history(before, patch_pair);
        Ok(CommandResult::changed(patch_pair))
    }
}

/// The style of the text `target` names; `None` when the item is gone. A
/// part with no stored designator or value text is refused: it has nowhere
/// to keep a style.
fn style_slot(
    sheet: &mut SchematicSheet,
    target: TextTarget,
) -> Result<Option<&mut TextStyle>, EngineError> {
    Ok(match target {
        TextTarget::Label(uuid) => (sheet.labels.iter_mut())
            .find(|label| label.uuid == uuid)
            .map(|label| &mut label.style),
        TextTarget::TextNote(uuid) => (sheet.text_notes.iter_mut())
            .find(|note| note.uuid == uuid)
            .map(|note| &mut note.style),
        TextTarget::SymbolReference(uuid) => {
            match sheet.symbols.iter_mut().find(|s| s.uuid == uuid) {
                Some(symbol) => Some(
                    (symbol.ref_text.as_mut())
                        .map(|prop| &mut prop.style)
                        .ok_or(EngineError::NoTextForBoldItalic("reference"))?,
                ),
                None => None,
            }
        }
        TextTarget::SymbolValue(uuid) => match sheet.symbols.iter_mut().find(|s| s.uuid == uuid) {
            Some(symbol) => Some(
                (symbol.val_text.as_mut())
                    .map(|prop| &mut prop.style)
                    .ok_or(EngineError::NoTextForBoldItalic("value"))?,
            ),
            None => None,
        },
        TextTarget::SheetName(_) | TextTarget::SheetFileName(_) | TextTarget::SheetEntry(_) => {
            sheet_font_mut(sheet, target).map(|font| &mut font.style)
        }
    })
}

/// The bold and italic the text `target` has on `sheet`; `None` when the
/// item is gone or a part has no stored text there.
pub fn stored_text_style(sheet: &SchematicSheet, target: TextTarget) -> Option<TextStyle> {
    match target {
        TextTarget::Label(uuid) => (sheet.labels.iter())
            .find(|label| label.uuid == uuid)
            .map(|label| label.style),
        TextTarget::TextNote(uuid) => (sheet.text_notes.iter())
            .find(|note| note.uuid == uuid)
            .map(|note| note.style),
        TextTarget::SymbolReference(uuid) => (sheet.symbols.iter())
            .find(|s| s.uuid == uuid)
            .and_then(|s| s.ref_text.as_ref())
            .map(|prop| prop.style),
        TextTarget::SymbolValue(uuid) => (sheet.symbols.iter())
            .find(|s| s.uuid == uuid)
            .and_then(|s| s.val_text.as_ref())
            .map(|prop| prop.style),
        TextTarget::SheetName(_) | TextTarget::SheetFileName(_) | TextTarget::SheetEntry(_) => {
            stored_sheet_font(sheet, target).map(|font| font.style)
        }
    }
}
