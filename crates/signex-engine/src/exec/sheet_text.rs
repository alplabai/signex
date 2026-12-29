//! The font of a sheet symbol's name, file name and sheet entry (#4400).
//! Family and bold / italic go through `SetTextFontFamily` and
//! `SetTextStyle` (`exec/font_family.rs`, `exec/text_style.rs`), which find
//! the text here; `Command::SetSheetTextSize` sets the size.

use crate::*;
use signex_types::schematic::{SchematicSheet, SheetTextFont};

/// The font of the sheet text `target` names; `None` when the item is gone
/// or `target` is not a sheet text.
pub(super) fn sheet_font_mut(
    sheet: &mut SchematicSheet,
    target: TextTarget,
) -> Option<&mut SheetTextFont> {
    let children = &mut sheet.child_sheets;
    match target {
        TextTarget::SheetName(uuid) => (children.iter_mut())
            .find(|child| child.uuid == uuid)
            .map(|child| &mut child.name_font),
        TextTarget::SheetFileName(uuid) => (children.iter_mut())
            .find(|child| child.uuid == uuid)
            .map(|child| &mut child.filename_font),
        TextTarget::SheetEntry(uuid) => (children.iter_mut())
            .flat_map(|child| child.pins.iter_mut())
            .find(|pin| pin.uuid == uuid)
            .map(|pin| &mut pin.font),
        TextTarget::Label(_)
        | TextTarget::TextNote(_)
        | TextTarget::SymbolReference(_)
        | TextTarget::SymbolValue(_) => None,
    }
}

/// The font the sheet text `target` has on `sheet`, as
/// [`sheet_font_mut`] finds it.
pub fn stored_sheet_font(sheet: &SchematicSheet, target: TextTarget) -> Option<&SheetTextFont> {
    let children = &sheet.child_sheets;
    match target {
        TextTarget::SheetName(uuid) => (children.iter())
            .find(|child| child.uuid == uuid)
            .map(|child| &child.name_font),
        TextTarget::SheetFileName(uuid) => (children.iter())
            .find(|child| child.uuid == uuid)
            .map(|child| &child.filename_font),
        TextTarget::SheetEntry(uuid) => (children.iter())
            .flat_map(|child| child.pins.iter())
            .find(|pin| pin.uuid == uuid)
            .map(|pin| &pin.font),
        TextTarget::Label(_)
        | TextTarget::TextNote(_)
        | TextTarget::SymbolReference(_)
        | TextTarget::SymbolValue(_) => None,
    }
}

impl Engine {
    pub(super) fn set_sheet_text_size(
        &mut self,
        before: SchematicSheet,
        target: TextTarget,
        size: Option<f64>,
    ) -> Result<CommandResult, EngineError> {
        if !target.is_sheet_text() {
            return Err(EngineError::NotASheetText);
        }
        let usable =
            |mm: f64| mm.is_finite() && mm > 0.0 && mm <= signex_types::format::MAX_TEXT_SIZE_MM;
        if size.is_some_and(|mm| !usable(mm)) {
            return Err(EngineError::InvalidSheetTextSize);
        }
        let Some(font) = sheet_font_mut(&mut self.document, target) else {
            return Ok(CommandResult::unchanged());
        };
        if font.size == size {
            return Ok(CommandResult::unchanged());
        }
        font.size = size;

        let patch_pair = PatchPair {
            semantic: SemanticPatch::StyleUpdated,
            document: DocumentPatch::CHILD_SHEETS,
        };
        self.record_history(before, patch_pair);
        Ok(CommandResult::changed(patch_pair))
    }
}

#[cfg(test)]
#[path = "sheet_text_tests.rs"]
mod tests;
