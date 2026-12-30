//! `set_board_string document=<board> id=<uuid> field=<field> value=<v>`
//! (#4383): one face field of one board string, through the engine edit the
//! String panel runs, as one undo step; answered with the string's face.

use std::path::Path;

use serde_json::Value;
use signex_commands::reply::{BoardStringFace, BoardStringReply, reply_data};
use signex_engine::pcb::primitive_edit::{TextEdit, text_edit_command};
use signex_i18n_ids::{MessageId, ids};
use signex_types::pcb::BoardText;
use uuid::Uuid;

use super::board::{BoardAnswer, labelled_edit};
use super::{CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::operand_value::OperandValues;
use crate::app::core::typed_mm::parse_number;
use crate::app::state::DocumentState;
use crate::app::state::queries::text;

/// The fields `set_board_string` takes, in the order its error lists them.
const FIELDS: [&str; 5] = ["font", "bold", "italic", "inverted", "inverted_margin"];

impl DocumentState {
    /// Nothing is run when the string already reads so.
    pub(super) fn plan_set_board_string(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.editable_output_board(call, operands)?;
        let id = text(operands, "id")
            .and_then(|id| Uuid::parse_str(id.trim()).ok())
            .ok_or_else(|| "`id` is a string's uuid".to_string())?;
        let (Some(field), Some(value)) = (text(operands, "field"), text(operands, "value")) else {
            let reason = "needs the operands `field` and `value`";
            return Err(reason.to_string().into());
        };
        let edit = field_edit(field, value)?;
        if !board.texts.iter().any(|t| t.uuid == id) {
            return Err(format!("no string {id} on the board").into());
        }
        let command =
            text_edit_command(board, &[id], &edit).map_err(|refusal| refusal.to_string())?;
        let answer = BoardAnswer::read(move |path, engine, changed| {
            let string = engine.board().texts.iter().find(|t| t.uuid == id);
            string.map_or(Value::Null, |string| {
                string_answer(path, string, engine.revision(), changed)
            })
        });
        labelled_edit(&path, board, command, field_label(field), answer)
    }
}

/// The string as the typed answer carries it.
fn string_answer(path: &Path, string: &BoardText, revision: u64, changed: bool) -> Value {
    let face = &string.face;
    let reply = BoardStringReply {
        document: path.display().to_string(),
        id: string.uuid.to_string(),
        text: string.text.clone(),
        revision,
        changed,
        face: BoardStringFace {
            font: face.font.clone(),
            bold: face.bold,
            italic: face.italic,
            inverted: face.inverted,
            inverted_margin: face.inverted_margin,
        },
    };
    reply_data(&reply).unwrap_or(Value::Null)
}

/// The Properties name of a field, for the undo label.
fn field_label(field: &str) -> MessageId {
    match field.trim() {
        "bold" => ids::PCB_PRIM_STRING_BOLD,
        "italic" => ids::PCB_PRIM_STRING_ITALIC,
        "inverted" => ids::PCB_PRIM_STRING_INVERTED,
        "inverted_margin" => ids::PCB_PRIM_STRING_INVERTED_MARGIN,
        _ => ids::PCB_PRIM_STRING_FONT,
    }
}

/// The edit `field` set to `value` asks for.
fn field_edit(field: &str, value: &str) -> Result<TextEdit, String> {
    let switch = || match value.trim() {
        "true" | "on" => Ok(true),
        "false" | "off" => Ok(false),
        _ => Err(format!("`{field}` takes `true` or `false`")),
    };
    Ok(match field.trim() {
        // A required operand is never empty, so `stroke` names the stroke font.
        "font" if value.trim().eq_ignore_ascii_case("stroke") => TextEdit::Font(String::new()),
        "font" => TextEdit::Font(value.to_string()),
        "bold" => TextEdit::Bold(switch()?),
        "italic" => TextEdit::Italic(switch()?),
        "inverted" => TextEdit::Inverted(switch()?),
        // `default` returns to the default share of the height.
        "inverted_margin" if value.trim().eq_ignore_ascii_case("default") => {
            TextEdit::InvertedMargin(None)
        }
        "inverted_margin" => TextEdit::InvertedMargin(Some(
            parse_number(value).ok_or("`inverted_margin` is a length in mm or `default`")?,
        )),
        _ => return Err(format!("`field` is one of {}", FIELDS.join(", "))),
    })
}
