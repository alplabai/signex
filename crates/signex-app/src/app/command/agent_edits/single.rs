//! One agent command that changes a document, as one labelled undo step
//! (#2253): the same group, label and repaint rules as `apply_edits`, for a
//! command the agent runs on its own. See `docs/AGENT_EDITS.md`, "Origin".

use iced::Task;
use signex_engine::StepOrigin;

use crate::app::Signex;
use crate::app::command::document_operands::named_sheet;
use crate::app::command::operand_handlers::OperandHandler;
use crate::app::projector::RefreshScope;
use crate::app::state::sheet_change::{StepEnd, StepStart};
use crate::keymap::AppCommandId;

use super::apply::file_name;
use super::land::record_served_step;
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
    // `run_operands` calls this only while the socket is served
    // (`agent.serving`).
    let step = match (app.document_state).open_agent_step(&path, StepOrigin::Socket) {
        StepStart::Open(step) => step,
        // A read-only sheet too: the handler's own check gives the person's
        // reason and the once-per-sheet Messages warning.
        StepStart::Plain => return handler(app, args),
        StepStart::Refused(why) => return (CommandOutcome::disabled(why), Task::none()),
    };
    let ran = handler(app, args);
    let done = matches!(ran.0, CommandOutcome::Ran | CommandOutcome::Answered(_));
    match (app.document_state).close_agent_step(step, done) {
        StepEnd::RolledBack => ran,
        StepEnd::Landed(step) => {
            let label = super::step_label::command_on(command.as_str(), &file_name(&path));
            let changed = !step.changed.is_empty();
            if changed {
                record_served_step(app, step.group, label.clone());
            }
            app.project_events(step.events, RefreshScope::Sheet);
            if changed {
                let group = step.group.get();
                crate::diagnostics::log_info(format!("{label} (undo group {group})"));
            }
            ran
        }
        StepEnd::Refused(refusal) => {
            app.project_events(refusal.events, RefreshScope::Sheet);
            (CommandOutcome::disabled(refusal.reason), Task::none())
        }
    }
}
