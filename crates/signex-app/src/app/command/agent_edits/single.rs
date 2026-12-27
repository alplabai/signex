//! One agent command that changes a document, as one labelled undo step
//! (#2253): the same group, label and repaint rules as `apply_edits`, for a
//! command the agent runs on its own. See `docs/AGENT_EDITS.md`, "Origin".

use std::collections::HashMap;

use iced::Task;
use signex_engine::DocumentPatch;

use crate::app::Signex;
use crate::app::command::document_operands::named_sheet;
use crate::app::command::operand_handlers::OperandHandler;
use crate::app::projector::RefreshScope;
use crate::app::state::sheet_change::StepLanding;
use crate::keymap::AppCommandId;

use super::apply::file_name;
use super::wire::step_refusal;

use super::super::{CommandArgs, CommandOutcome};

use super::super::Ran;

/// Is `command` one an agent's run turns into a labelled undo step? Exactly
/// the commands that may be an edit of `apply_edits`, plus those a list does
/// not carry yet (`step_refusal`): so not `apply_edits` itself, which runs a
/// transaction of its own, nor the project-wide `assign_net_class`, which
/// leaves only a pick marker (no group).
pub(crate) fn runs_as_one_step(command: &AppCommandId) -> bool {
    step_refusal(command).is_none()
}

/// Run `handler` for `command` inside one engine transaction on the sheet its
/// `document` names. What it changed becomes one step stamped with a new
/// group and labelled "Command client: <command> on <file>"; a refusal rolls
/// back. A sheet the command brings in (`join_agent_step`, #2501) commits
/// under the same group, recorded as a cross-sheet agent step.
pub(crate) fn run_as_one_step(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
    handler: OperandHandler,
) -> Ran {
    // No sheet named or loaded: the handler says so itself.
    let Ok(path) = named_sheet(app, args, "the command") else {
        return handler(app, args);
    };
    let Some(engine) = app.document_state.engines.get_mut(&path) else {
        return handler(app, args);
    };
    if let Err(error) = engine.begin_transaction() {
        // A read-only sheet: the handler's own check gives the person's
        // reason and the once-per-sheet Messages warning.
        if matches!(error, signex_engine::EngineError::ReadOnly) {
            return handler(app, args);
        }
        return (CommandOutcome::disabled(error.to_string()), Task::none());
    }
    let edits = &mut app.document_state.agent_edits;
    let previous = edits.target.replace(path.clone());
    edits.owed = DocumentPatch::NONE;
    let ran = handler(app, args);
    let edits = &mut app.document_state.agent_edits;
    let owed = std::mem::take(&mut edits.owed);
    edits.target = previous;
    if !app.document_state.engines.contains_key(&path) {
        app.document_state.roll_back_sheets(&[]);
        return (
            CommandOutcome::disabled("the sheet is not loaded"),
            Task::none(),
        );
    }
    let sheets = [path];
    if !matches!(ran.0, CommandOutcome::Ran | CommandOutcome::Answered(_)) {
        app.document_state.roll_back_sheets(&sheets);
        return ran;
    }
    let label = super::step_label::command_on(command.as_str(), &file_name(&sheets[0]));
    let landed = app.document_state.land_step(StepLanding {
        sheets: &sheets,
        // The refresh owed is the command's own sheet's; a joined one is
        // refreshed whole.
        owed: HashMap::from([(sheets[0].clone(), owed)]),
        label: label.clone(),
        origin: &app.agent.origin,
        says_notices: true,
    });
    match landed {
        Ok(step) => {
            app.project_events(step.events, RefreshScope::Sheet);
            if !step.changed.is_empty() {
                let group = step.group.get();
                crate::diagnostics::log_info(format!("{label} (undo group {group})"));
            }
            ran
        }
        Err(refusal) => {
            app.project_events(refusal.events, RefreshScope::Sheet);
            let why = format!("{}. Nothing was applied", refusal.reason);
            (CommandOutcome::disabled(why), Task::none())
        }
    }
}
