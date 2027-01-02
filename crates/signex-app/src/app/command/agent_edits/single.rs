//! One agent command that changes a document, as one labelled undo step
//! (#2253): the same group, label and repaint rules as `apply_edits`, for a
//! command the agent runs on its own. See `docs/AGENT_EDITS.md`, "Origin".

use std::path::Path;

use signex_engine::StepOrigin;

use crate::app::Signex;
use crate::app::command::core_route::{RunBy, run_core, run_route};
use crate::app::command::document_operands::named_sheet;
use crate::app::command::operand_handlers::{AppCommands, AppRoute, refused};
use crate::app::core::ports::admission::RunRight;
use crate::app::projector::RefreshScope;
use crate::app::state::command_registry::CommandRoute;
use crate::app::state::sheet_change::{LandedStep, StepEnd, StepStart};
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
pub(crate) fn runs_as_one_step(commands: &AppCommands, command: &AppCommandId) -> bool {
    step_refusal(commands, command).is_none()
}

/// Run `command` by `route` and its `right`, for a request that came over
/// `transport`, inside one engine transaction on the sheet its `document`
/// names. What it changed becomes one step stamped with a new group and
/// labelled "Command client: <command> on <file>"; a refusal rolls back. A
/// sheet the command brings in (`join_agent_step`, #2501) commits under the
/// same group, recorded as a cross-sheet agent step. The step is opened and
/// closed here around an old handler, and around a command of the core that
/// edits a sheet other than the one it names; for any other command of the
/// core, the core makes it.
pub(crate) fn run_command_as_step(
    app: &mut Signex,
    (command, right): (&AppCommandId, &RunRight),
    args: &CommandArgs,
    route: AppRoute,
    transport: StepOrigin,
) -> Ran {
    let asked_by = (command, RunBy::Right(right));
    // No sheet named or loaded: the handler says so itself.
    let Ok(path) = named_sheet(app, args, "the command") else {
        return run_route(app, asked_by, route, args);
    };
    let label = super::step_label::command_on(command.as_str(), &file_name(&path));
    let edit = if let CommandRoute::Core(handler) = route {
        StepEdit::MakesItsStep(Box::new(move |app: &mut Signex, step| {
            run_core(app, asked_by, handler, args, Some(step))
        }))
    } else {
        StepEdit::InStep(Box::new(move |app: &mut Signex| {
            run_route(app, asked_by, route, args)
        }))
    };
    run_as_one_step(app, &path, (transport, label), edit)
}

/// An edit that is given the transport and the label of the step it makes.
type StepMaker<'a> = Box<dyn FnOnce(&mut Signex, (StepOrigin, String)) -> Ran + 'a>;

/// An edit [`run_as_one_step`] runs, by who makes its step.
pub(crate) enum StepEdit<'a> {
    /// It needs the step open around it. A sheet it brings in joins the step.
    InStep(Box<dyn FnOnce(&mut Signex) -> Ran + 'a>),
    /// It makes the step itself, from the transport and the label.
    MakesItsStep(StepMaker<'a>),
}

/// Run `edit` as one step on the sheet at `path`, for a request that came over
/// the transport given, recorded under the label given. Both kinds of edit
/// come through this one function, because it alone may call the core's
/// operations of such a step (`scripts/sheet-change-entries.txt`): a second
/// function for one kind would be a second way in.
pub(crate) fn run_as_one_step(
    app: &mut Signex,
    path: &Path,
    (transport, label): (StepOrigin, String),
    edit: StepEdit<'_>,
) -> Ran {
    let edit = match edit {
        StepEdit::InStep(edit) => edit,
        StepEdit::MakesItsStep(edit) => {
            return match app.document_state.end_typing_at(path, transport) {
                Ok(()) => edit(app, (transport, label)),
                Err(why) => refused(why),
            };
        }
    };
    let step = match (app.document_state).open_agent_step(path, transport) {
        StepStart::Open(step) => step,
        // A read-only sheet too: the edit's own check gives the person's
        // reason and the once-per-sheet Messages warning.
        StepStart::Plain => return edit(app),
        StepStart::Refused(why) => return refused(why),
    };
    let ran = edit(app);
    let done = matches!(ran.0, CommandOutcome::Ran | CommandOutcome::Answered(_));
    match (app.document_state).close_agent_step(step, done) {
        StepEnd::RolledBack => ran,
        StepEnd::Landed(step) => {
            show_landed_step(app, step, label);
            ran
        }
        StepEnd::Refused(refusal) => {
            app.project_events(refusal.events, RefreshScope::Sheet);
            refused(refusal.reason)
        }
    }
}

/// Record `step` under `label` when it changed something, show it, and name it
/// in Messages. Recorded first: what is shown of it may ask whose step it is.
pub(crate) fn show_landed_step(app: &mut Signex, step: LandedStep, label: String) {
    let changed = !step.changed.is_empty();
    if changed {
        record_served_step(app, step.group, label.clone());
    }
    app.project_events(step.events, RefreshScope::Sheet);
    if changed {
        let group = step.group.get();
        crate::diagnostics::log_info(format!("{label} (undo group {group})"));
    }
}
