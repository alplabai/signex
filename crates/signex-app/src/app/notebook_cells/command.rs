//! `run_notebook_cells {document, cell?, stop?}` (#2977): Run cell with
//! `cell` naming its label, Run all without it, Esc with `stop=true`, on the
//! notebook tab of the named project. It answers once the run started;
//! the cells' states land on the tab and in `notebook_compile`'s answer.
//! An agent may run it only when Preferences ▸ Notebook allows agents to
//! (DECISIONS 2026-11-27, Q66).

use iced::Task;
use serde_json::json;
use signex_i18n::{Translatable, ids};
use signex_notebook::cell::notebook_cells;

use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::notebook_project::{because, refusal};
use crate::app::{Message, Signex};

type Ran = (CommandOutcome, Task<Message>);

fn text<'a>(args: &'a CommandArgs, name: &str) -> Option<&'a str> {
    match args.operand(name) {
        Some(OperandValue::Text(text)) => Some(text.trim()),
        _ => None,
    }
}

pub(crate) fn run_notebook_cells(app: &mut Signex, args: &CommandArgs) -> Ran {
    if app.agent.serving && !app.ui_state.notebook_tabs.cells.prefs.agents_may_run {
        return refusal(Translatable::new(ids::NOTEBOOK_CELLS_CMD_AGENTS_OFF));
    }
    let id = match app.rules_project_named(args).map_err(because) {
        Ok(id) => id,
        Err(reason) => return refusal(reason),
    };
    let Some((doc, tab)) = app.notebook_parts(id) else {
        return refusal(Translatable::new(ids::NOTEBOOK_TAB_CMD_NOT_OPEN));
    };
    if text(args, "stop") == Some("true") {
        let stopped = tab.cells.is_running();
        app.stop_notebook_cells(id);
        return (
            CommandOutcome::Answered(json!({ "stopped": stopped })),
            Task::none(),
        );
    }
    if tab.cells.is_running() {
        return refusal(Translatable::new(ids::NOTEBOOK_CELLS_CMD_BUSY));
    }
    let label = text(args, "cell").map(str::to_string);
    if let Some(label) = &label {
        let (cells, _) = notebook_cells(&doc.compile_sources());
        if !cells.iter().any(|cell| cell.label == *label) {
            return refusal(
                Translatable::new(ids::NOTEBOOK_CELLS_CMD_UNKNOWN_CELL).arg("label", label.clone()),
            );
        }
    }
    let task = app.run_notebook_cells_by_label(id, label.clone());
    let tab = app.ui_state.notebook_tabs.get(&id);
    let asking = tab
        .and_then(|tab| tab.cells.asking.as_ref())
        .map(|(question, _)| question);
    let answer = json!({
        "started": tab.is_some_and(|tab| tab.cells.is_running()),
        "cell": label,
        "waiting_for": asking,
    });
    (CommandOutcome::Answered(answer), task)
}
