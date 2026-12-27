//! The router of the commands that moved into the core
//! (`state/commands/`): the handler plans over the core's state, and
//! `run_on_target` runs the plan as it runs every handler's.

use super::operand_handlers::refused;
use super::placement_operands::{Planned, RunShown, run_on_document, run_on_target};
use super::{CommandArgs, CommandOutcome, OperandHandler, Ran};
use crate::app::Signex;
use crate::app::core::call_context::CallContext;
use crate::app::state::command_registry::CommandRoute;
use crate::app::state::commands::{CoreHandler, PlanRefusal};

/// Run a command from its operands by `route`.
pub(super) fn run_route(
    app: &mut Signex,
    route: CommandRoute<OperandHandler>,
    args: &CommandArgs,
) -> Ran {
    match route {
        CommandRoute::GuiOnly => refused(NOT_RUN),
        CommandRoute::Handler(handler) => handler(app, args),
        CommandRoute::Core(handler) => run_core(app, handler, args),
    }
}

/// The refusal of a command nothing runs from operands.
pub(super) const NOT_RUN: &str = "operands are declared but not run yet (#1934)";

fn run_core(app: &mut Signex, handler: CoreHandler, args: &CommandArgs) -> Ran {
    run_on_document(app, args, |app| {
        let ran = run_on_target(app, RunShown::COMMAND, |app| {
            let state = &app.document_state;
            let target = state.edit_path().ok_or("no schematic is open")?;
            let call = CallContext {
                target: target.to_path_buf(),
            };
            match handler(state, &call, &args.operands.values) {
                Ok(plan) => Ok(Planned {
                    commands: plan.commands,
                    kept: CommandOutcome::Answered(plan.answer),
                }),
                Err(PlanRefusal::Named(reason)) => Ok(Planned {
                    commands: Vec::new(),
                    kept: CommandOutcome::Disabled { reason },
                }),
                Err(PlanRefusal::Text(reason)) => Err(reason),
            }
        });
        ran.map(|mut landed| {
            // Whether the sheet changed is the run's to say, not the plan's.
            if let CommandOutcome::Answered(answer) = &mut landed.kept
                && let Some(changed) = answer.get_mut("changed")
            {
                *changed = landed.changed.into();
            }
            landed.kept
        })
    })
}
