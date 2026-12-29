//! `set_board_string` (#4383): a board string's face fields as an agent or
//! the CLI sets them, on the board `document` names: the same engine edits
//! the String panel runs, one board undo step each, answered with the
//! string's face as JSON.

use iced::Task;
use signex_commands::reply::{BoardStringFace, BoardStringReply, reply_data};
use signex_engine::pcb::primitive_edit::{TextEdit, text_edit_command};
use signex_i18n::{ids, t};
use signex_types::pcb::BoardText;
use uuid::Uuid;

use super::operand_handlers::refused;
use super::{CommandArgs, CommandOutcome, OperandValue, Ran};
use crate::app::Signex;
use crate::app::state::pcb_edit::CheckedStep;
use crate::panels::pcb_primitive_properties::parse_number;

/// The fields `set_board_string` takes, in the order its error lists them.
const FIELDS: [&str; 5] = ["font", "bold", "italic", "inverted", "inverted_margin"];

fn text<'a>(args: &'a CommandArgs, name: &str) -> Option<&'a str> {
    match args.operand(name) {
        Some(OperandValue::Text(text)) => Some(text.as_str()),
        _ => None,
    }
}

/// The string as the typed answer carries it.
fn answer(path: &std::path::Path, string: &BoardText, revision: u64, changed: bool) -> Ran {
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
    match reply_data(&reply) {
        Ok(data) => (CommandOutcome::Answered(data), Task::none()),
        Err(error) => refused(error),
    }
}

/// The Properties name of a field, for the undo label.
fn field_label(field: &str) -> signex_i18n::MessageId {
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

/// `set_board_string document=<board> id=<uuid> field=<field> value=<v>`:
/// one face field of one string, one undo step; nothing when it already
/// reads so.
pub(super) fn set_board_string(app: &mut Signex, args: &CommandArgs) -> Ran {
    let path = match app.editable_named_board(args) {
        Ok(path) => path,
        Err(reason) => return refused(reason),
    };
    let Some(id) = text(args, "id").and_then(|id| Uuid::parse_str(id.trim()).ok()) else {
        return refused("`id` is a string's uuid");
    };
    let (Some(field), Some(value)) = (text(args, "field"), text(args, "value")) else {
        return refused("needs the operands `field` and `value`");
    };
    let edit = match field_edit(field, value) {
        Ok(edit) => edit,
        Err(reason) => return refused(reason),
    };
    let Some(engine) = app.document_state.board_engine(&path) else {
        return refused("the board is not open");
    };
    let revision = engine.revision();
    let board = engine.board();
    let Some(string) = board.texts.iter().find(|t| t.uuid == id) else {
        return refused(format!("no string {id} on the board"));
    };
    let command = match text_edit_command(board, &[id], &edit) {
        Ok(Some(command)) => command,
        Ok(None) => return answer(&path, string, revision, false),
        Err(refusal) => return refused(refusal.to_string()),
    };
    let label = t!(app.ui_state.i18n, field_label(field)).into_string();
    let step = CheckedStep {
        label: &label,
        expected_revision: revision,
    };
    if let Err(error) = app.execute_board_commands(&path, vec![command], Some(step)) {
        return refused(error.to_string());
    }
    let Some(engine) = app.document_state.board_engine(&path) else {
        return refused("the board is not open");
    };
    let Some(string) = engine.board().texts.iter().find(|t| t.uuid == id) else {
        return refused("the string is gone");
    };
    answer(&path, string, engine.revision(), true)
}
