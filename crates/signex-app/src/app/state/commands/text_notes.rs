//! The Frame and Size sections of a rich text note (#1114, mockup row 203):
//! `set_text_note_frame` and `set_text_note_size`. A length typed in
//! Properties plans the same edit (`command/rich_note_operands.rs`). Rules:
//! docs/CLI.md, "Rich text notes".

use std::path::Path;

use serde_json::json;
use signex_engine::{Command, Engine, TextNoteProps};
use signex_types::schematic::{NoteFrame, NoteSize, RichNoteLayout, TextNote};
use uuid::Uuid;

use super::edit_sheet::plan_on_edit_sheet;
use super::{AskedAs, CommandCall, CommandPlan, PlanRefusal, RunShown, SheetPlan, text};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::DocumentState;

impl DocumentState {
    /// `set_text_note_frame id=.. frame=none|border|filled [border=mm|auto]
    /// [padding=mm] [document=..]`.
    pub(super) fn plan_set_text_note_frame(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(self, call, operands, |sheet| {
            let id = self.placed_object(sheet, operands)?;
            let word = text(operands, "frame")?;
            let frame = NoteFrame::from_word(word.trim())
                .ok_or_else(|| format!("`frame` is `none`, `border` or `filled`, got `{word}`"))?;
            let mut layout = RichNoteLayout {
                frame,
                ..self.text_note_layout(sheet, id)?
            };
            if let Some(border) = optional(operands, "border") {
                layout.border_mm = border_mm(border)?;
            }
            if let Some(padding) = optional(operands, "padding") {
                layout.padding_mm = length_mm(padding, "padding")?;
            }
            Ok(self.plan_text_note_layout(sheet, id, layout)?)
        })
    }

    /// `set_text_note_size id=.. sizing=fit_text|fixed_width|fixed_box
    /// [width=mm] [height=mm] [document=..]`.
    pub(super) fn plan_set_text_note_size(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(self, call, operands, |sheet| {
            let id = self.placed_object(sheet, operands)?;
            let word = text(operands, "sizing")?;
            let size = NoteSize::from_word(word.trim()).ok_or_else(|| {
                format!("`sizing` is `fit_text`, `fixed_width` or `fixed_box`, got `{word}`")
            })?;
            let mut layout = RichNoteLayout {
                size,
                ..self.text_note_layout(sheet, id)?
            };
            if let Some(width) = optional(operands, "width") {
                layout.width_mm = length_mm(width, "width")?;
            }
            if let Some(height) = optional(operands, "height") {
                layout.height_mm = length_mm(height, "height")?;
            }
            Ok(self.plan_text_note_layout(sheet, id, layout)?)
        })
    }

    /// The Frame and Size sections of the text note `id` on the sheet at
    /// `sheet`.
    pub(crate) fn text_note_layout(
        &self,
        sheet: &Path,
        id: Uuid,
    ) -> Result<RichNoteLayout, String> {
        self.text_note(sheet, id).map(|(_, note)| note.rich)
    }

    /// The edit that makes `layout` the Frame and Size sections of the text
    /// note `id` on the sheet at `sheet`. The answer is the note's place and
    /// the sections as given.
    pub(crate) fn plan_text_note_layout(
        &self,
        sheet: &Path,
        id: Uuid,
        layout: RichNoteLayout,
    ) -> Result<SheetPlan, String> {
        let (engine, note) = self.text_note(sheet, id)?;
        let command = Command::UpdateTextNoteProps {
            note_id: id,
            props: Box::new(TextNoteProps {
                rich: Some(layout),
                ..Default::default()
            }),
        };
        if let Some(reason) = engine.lock_refusal(&command) {
            return Err(reason);
        }
        Ok(SheetPlan {
            sheet: sheet.to_path_buf(),
            commands: vec![command],
            answer: json!({
                "id": id.to_string(),
                "kind": "text",
                "position": [note.position.x, note.position.y],
                "frame": layout.frame.as_str(),
                "border_mm": layout.border_mm,
                "padding_mm": layout.padding_mm,
                "sizing": layout.size.as_str(),
                "width_mm": layout.width_mm,
                "height_mm": layout.height_mm,
            }),
            shown: RunShown::COMMAND,
            asked: AskedAs::Operands,
        })
    }

    fn text_note(&self, sheet: &Path, id: Uuid) -> Result<(&Engine, &TextNote), String> {
        let engine = self.engines.get(sheet).ok_or("no schematic is open")?;
        (engine.document().text_notes.iter())
            .find(|note| note.uuid == id)
            .map(|note| (engine, note))
            .ok_or_else(|| format!("{id} is not a text note"))
    }

    /// The `id` operand, the id of an object of any kind on the sheet at
    /// `sheet`.
    fn placed_object(&self, sheet: &Path, operands: &OperandValues) -> Result<Uuid, String> {
        let id = text(operands, "id")?;
        let uuid = Uuid::parse_str(id.trim())
            .map_err(|_| format!("`id` must be an object id (a uuid), got `{id}`"))?;
        let engine = self.engines.get(sheet).ok_or("no schematic is open")?;
        signex_engine::placed_item(engine.document(), uuid)
            .map(|item| item.uuid)
            .ok_or_else(|| format!("no placed object {uuid} on this sheet"))
    }
}

/// The text of the optional operand `name`, trimmed.
fn optional<'a>(operands: &'a OperandValues, name: &str) -> Option<&'a str> {
    match operands.get(name) {
        Some(OperandValue::Text(value)) => Some(value.trim()),
        _ => None,
    }
}

/// A length in mm at or above zero, from the operand `name`'s `text`.
fn length_mm(text: &str, name: &str) -> Result<f64, String> {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|mm| mm.is_finite() && *mm >= 0.0)
        .ok_or_else(|| format!("`{name}` is a length in mm at or above zero, got `{text}`"))
}

/// A border width: `auto` (the sheet's line width) or a length in mm.
fn border_mm(text: &str) -> Result<Option<f64>, String> {
    if text.eq_ignore_ascii_case("auto") || text.is_empty() {
        return Ok(None);
    }
    length_mm(text, "border").map(Some)
}
