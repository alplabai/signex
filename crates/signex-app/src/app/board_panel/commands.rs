//! `panelize_board` from its operands (#2410): an agent or the CLI names the
//! board (`document`) and gets the panel as JSON, the same JSON
//! `board_panel` reads. The edit runs the same path as the menu row, one
//! undo step.

use iced::Task;
use serde_json::{Value, json};

use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::state::queries::panel_answer;
use crate::app::{Message, Signex};

/// `panelize_board document=<board>`: the default panel; a board that has
/// one keeps it (`changed: false`).
pub(crate) fn panelize_board(
    app: &mut Signex,
    args: &CommandArgs,
) -> (CommandOutcome, Task<Message>) {
    let outcome = match panelized(app, args) {
        Ok(answer) => CommandOutcome::Answered(answer),
        Err(reason) => CommandOutcome::disabled(reason),
    };
    (outcome, Task::none())
}

fn panelized(app: &mut Signex, args: &CommandArgs) -> Result<Value, String> {
    let path = app.named_output_board(args)?;
    let changed = app.panelize(&path)?;
    let mut answer = panel_answer(&app.document_state, &path)?;
    answer["changed"] = json!(changed);
    Ok(answer)
}
