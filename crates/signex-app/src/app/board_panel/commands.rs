//! The panel commands from their operands (#2410): an agent or the CLI names
//! the board (`document`) and gets the panel as JSON after each edit, the
//! same JSON `board_panel` reads. The edits run the same path as the menu
//! rows and the Properties panel, one undo step each.

use std::path::Path;

use iced::Task;
use serde_json::json;
use signex_types::pcb_panel::PanelField;

use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::state::queries::panel_answer;
use crate::app::{Message, Signex};

type Ran = (CommandOutcome, Task<Message>);

fn refused(reason: impl Into<String>) -> Ran {
    (CommandOutcome::disabled(reason), Task::none())
}

fn text<'a>(args: &'a CommandArgs, name: &str) -> Option<&'a str> {
    match args.operand(name) {
        Some(OperandValue::Text(text)) => Some(text.as_str()),
        _ => None,
    }
}

/// The answer after an edit: the panel as it now is and whether it changed.
fn edited(app: &Signex, path: &Path, changed: Result<bool, String>) -> Ran {
    let changed = match changed {
        Ok(changed) => changed,
        Err(reason) => return refused(reason),
    };
    match panel_answer(&app.document_state, path) {
        Ok(mut answer) => {
            answer["changed"] = json!(changed);
            (CommandOutcome::Answered(answer), Task::none())
        }
        Err(reason) => refused(reason),
    }
}

/// `panelize_board document=<board>`: the default panel; a board that has
/// one keeps it (`changed: false`).
pub(crate) fn panelize_board(app: &mut Signex, args: &CommandArgs) -> Ran {
    let path = match app.named_output_board(args) {
        Ok(path) => path,
        Err(reason) => return refused(reason),
    };
    let changed = app.panelize(&path);
    edited(app, &path, changed)
}

/// `remove_board_panel document=<board>`: the board on its own again;
/// refused for a board without a panel.
pub(crate) fn remove_board_panel(app: &mut Signex, args: &CommandArgs) -> Ran {
    let path = match app.named_output_board(args) {
        Ok(path) => path,
        Err(reason) => return refused(reason),
    };
    let changed = app.remove_panel(&path);
    edited(app, &path, changed)
}

/// `set_board_panel document=<board> field=<setting> value=<text>`: one
/// setting, a whole number, a length in mm, or `mouse_bites` / `v_score`.
pub(crate) fn set_board_panel(app: &mut Signex, args: &CommandArgs) -> Ran {
    let path = match app.named_output_board(args) {
        Ok(path) => path,
        Err(reason) => return refused(reason),
    };
    let Some(field) = text(args, "field").and_then(PanelField::from_id) else {
        let known: Vec<&str> = PanelField::ALL.iter().map(|f| f.id()).collect();
        return refused(format!("`field` is one of {}", known.join(", ")));
    };
    let Some(value) = text(args, "value") else {
        return refused("needs the operand `value`");
    };
    let changed = app.edit_board_panel(&path, |panel| field.set_text(panel, value));
    edited(app, &path, changed)
}
