//! `apply_rich_note_edit` (#1114, mockup row 203): the text of a rich note
//! set from its operands. The router closes the window's editor of the note
//! once the edit has run. Rules: `docs/CLI.md`, "Rich text notes".

use serde_json::json;
use signex_engine::{Command, TextTarget};
use signex_i18n_ids::{Translatable, ids};
use signex_types::schematic::{SchematicSheet, SelectedItem, TextNoteFormat};

use super::properties::{ObjectEdit, object_id};
use super::{CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::DocumentState;

impl DocumentState {
    /// `apply_rich_note_edit id=.. source=.. [document=..]`: the note's text
    /// becomes `source`, one undo step. A call without `source` is refused:
    /// only the editor's own Apply (its button and key) applies the person's
    /// typing (Caner, 2026-11-27).
    pub(super) fn plan_apply_rich_note_edit(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let Some(OperandValue::Text(source)) = operands.get("source") else {
            return Err(PlanRefusal::Named(Translatable::new(
                ids::OVERLAY_RICH_NOTE_NEEDS_SOURCE,
            )));
        };
        let plan = self.plan_object_edit(call, operands, |sheet, item| {
            Ok(ObjectEdit {
                command: source_command(sheet, item, source)?,
                adds: vec![("text", json!(source)), ("applied", json!(true))],
            })
        })?;
        let note = object_id(operands)?;
        Ok(match plan {
            CommandPlan::Sheet(plan) => CommandPlan::NoteSource { plan, note },
            other => other,
        })
    }
}

fn source_command(
    sheet: &SchematicSheet,
    item: SelectedItem,
    source: &str,
) -> Result<Command, String> {
    let rich = (sheet.text_notes.iter())
        .any(|note| note.uuid == item.uuid && note.format == TextNoteFormat::Typst);
    if !rich {
        return Err(
            "only a rich text note has a Typst source; set its format to `typst` first".to_string(),
        );
    }
    Ok(Command::UpdateText {
        target: TextTarget::TextNote(item.uuid),
        value: source.to_string(),
    })
}
