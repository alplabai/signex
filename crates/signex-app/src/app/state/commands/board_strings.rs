//! `set_board_string document=<board> id=<uuid> field=<field> value=<v>`
//! (#4383): one face field, or its own mirror (#4503), of one board string,
//! through the engine edit the String panel runs, as one undo step;
//! answered with the string's face and mirror.

use std::path::Path;

use serde_json::Value;
use signex_commands::reply::{BoardStringBox, BoardStringFace, BoardStringReply, reply_data};
use signex_engine::pcb::primitive_edit::{TextEdit, text_edit_command};
use signex_i18n_ids::{MessageId, ids};
use signex_types::pcb::BoardText;
use uuid::Uuid;

use super::board::{BoardAnswer, labelled_edit};
use super::string_face::{FIELDS, field_edit};
use super::{CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;
use crate::app::state::queries::text;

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
        let edit = string_edit(field, value)?;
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
        labelled_edit(&path, board, command, field_label(field.trim()), answer)
    }
}

/// The edit `field` set to `value` asks for: a face field, as
/// `set_footprint_text` reads it, or the string's own `mirrored` (#4503),
/// `true`, `false` or `side` to follow its layer's side again. A
/// footprint's free text takes the same words (#4582).
pub(super) fn string_edit(field: &str, value: &str) -> Result<TextEdit, String> {
    if field.trim() != MIRRORED {
        if !FIELDS.contains(&field.trim()) {
            return Err(format!(
                "`field` is one of {}, {MIRRORED}",
                FIELDS.join(", ")
            ));
        }
        return field_edit(field, value);
    }
    Ok(TextEdit::Mirrored(match value.trim() {
        "true" | "on" => Some(true),
        "false" | "off" => Some(false),
        "side" => None,
        _ => return Err(format!("`{MIRRORED}` takes `true`, `false` or `side`")),
    }))
}

/// The field of the string's own mirror; the face fields are
/// `string_face::FIELDS`.
const MIRRORED: &str = "mirrored";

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
            inverted_box: face.inverted_box.map(|saved| BoardStringBox {
                width: saved.width,
                height: saved.height,
            }),
        },
        mirrored: string.mirrored,
    };
    reply_data(&reply).unwrap_or(Value::Null)
}

/// The Properties name of a trimmed field, for the undo label.
pub(super) fn field_label(field: &str) -> MessageId {
    match field {
        "bold" => ids::PCB_PRIM_STRING_BOLD,
        "italic" => ids::PCB_PRIM_STRING_ITALIC,
        "inverted" => ids::PCB_PRIM_STRING_INVERTED,
        "inverted_margin" => ids::PCB_PRIM_STRING_INVERTED_MARGIN,
        MIRRORED => ids::PCB_PRIM_STRING_MIRROR,
        _ => ids::PCB_PRIM_STRING_FONT,
    }
}
