//! The router of the commands that moved into the core
//! (`state/commands/`): the handler plans over the core's state, and each
//! kind of plan runs through the one commit that kind of document has.

use std::path::Path;

use iced::Task;
use serde_json::Value;
use signex_engine::pcb::BoardCommand;
use signex_engine::{Command, StepOrigin};
use signex_i18n::t;
use signex_i18n_ids::{MessageId, Translatable};

use super::document_operands::named;
use super::operand_handlers::refused;
use super::placement_operands::{CallStep, OwnStep, Planned, RunShown, run_click, run_on_target};
use super::{CommandArgs, CommandOutcome, OperandHandler, Ran};
use crate::app::Signex;
use crate::app::state::command_registry::CommandRoute;
use crate::app::state::commands::modules::refused_why;
use crate::app::state::commands::{
    AskedAs, BoardAnswer, BoardPlan, CommandPlan, CoreHandler, DiagramPlan, PlanRefusal,
    ProjectPlan, SheetPlan,
};
use crate::app::state::pcb_edit::CheckedStep;
use crate::keymap::AppCommandId;

/// Run `command` from its operands by `route`.
pub(super) fn run_route(
    app: &mut Signex,
    command: &AppCommandId,
    route: CommandRoute<OperandHandler>,
    args: &CommandArgs,
) -> Ran {
    match route {
        CommandRoute::GuiOnly => refused(NOT_RUN),
        CommandRoute::Handler(handler) => handler(app, args),
        CommandRoute::Core(handler) => run_core(app, command, handler, args, None),
    }
}

/// The refusal of a command nothing runs from operands.
pub(super) const NOT_RUN: &str = "operands are declared but not run yet (#1934)";

/// Run a command of the core. `own_step` is the transport of a request that is
/// an undo step of its own on a sheet, and that step's label.
pub(super) fn run_core(
    app: &mut Signex,
    command: &AppCommandId,
    handler: CoreHandler,
    args: &CommandArgs,
    own_step: Option<(StepOrigin, String)>,
) -> Ran {
    let call = app.call_context(named(app, args));
    let planned = handler(&app.document_state, &call, &args.operands.values);
    if matches!(planned, Err(PlanRefusal::DiagramNotOpen(_)))
        && let Some(waiting) = app.open_diagram_first(command.as_str(), args)
    {
        return waiting;
    }
    let ran = planned.and_then(|plan| match plan {
        CommandPlan::Sheet(plan) => {
            run_sheet(app, plan, own_step, args.operand("document").is_some())
        }
        CommandPlan::Board(plan) => run_board(app, plan),
        CommandPlan::Project(plan) => run_project(app, plan),
        CommandPlan::Diagram(plan) => run_diagram(app, plan),
    });
    match ran {
        Ok(answer) => (CommandOutcome::Answered(answer), Task::none()),
        Err(refusal) => refuse(app, refusal),
    }
}

/// Say why the command did nothing.
fn refuse(app: &mut Signex, refusal: PlanRefusal) -> Ran {
    match refusal {
        PlanRefusal::Text(reason) => refused(reason),
        PlanRefusal::Named(reason) | PlanRefusal::DiagramNotOpen(reason) => {
            (CommandOutcome::Disabled { reason }, Task::none())
        }
        PlanRefusal::OnSheet { sheet, reason } => {
            let admitted = app.on_edit_target(&sheet, |app| {
                run_on_target(app, RunShown::COMMAND, |_| Ok(work(Vec::new(), None)))
            });
            match admitted {
                Ok(_) => refuse(app, *reason),
                Err(barred) => refused(barred),
            }
        }
    }
}

fn work(commands: Vec<Command>, step: Option<OwnStep>) -> Planned<()> {
    Planned {
        commands,
        kept: (),
        step,
    }
}

fn run_sheet(
    app: &mut Signex,
    plan: SheetPlan,
    own_step: Option<(StepOrigin, String)>,
    names_document: bool,
) -> Result<Value, PlanRefusal> {
    let SheetPlan {
        sheet,
        commands,
        answer,
        shown,
        asked,
    } = plan;
    let step = own_step.map(|(transport, label)| {
        OwnStep::Request(CallStep {
            call: app.call_context(sheet.clone()),
            transport,
            label,
        })
    });
    let work = work(commands, step);
    let landed = match asked {
        // Without `document` the edit is one of the sheet in view, whose
        // canvas and Properties follow it.
        AskedAs::Operands if !names_document => run_on_target(app, shown, |_| Ok(work)),
        AskedAs::Operands => {
            app.on_edit_target(&sheet, |app| run_on_target(app, shown, |_| Ok(work)))
        }
        // The sheet edits already go to is edited as it is, so a person's run
        // refreshes the canvas as the click does.
        AskedAs::Click if app.document_state.edit_path() == Some(sheet.as_path()) => {
            run_click(app, shown, work)
        }
        AskedAs::Click => app.on_edit_target(&sheet, |app| run_click(app, shown, work)),
    }?;
    Ok(with_changed(answer, landed.changed))
}

fn run_board(app: &mut Signex, plan: BoardPlan) -> Result<Value, PlanRefusal> {
    let BoardPlan {
        board,
        commands,
        label,
        refused_as,
        answer,
    } = plan;
    let changed = if commands.is_empty() {
        None
    } else {
        let ran = commit_board(app, &board, commands, label);
        Some(ran.map_err(|why| match refused_as {
            Some(id) => PlanRefusal::Named(Translatable::new(id).arg("why", why)),
            None => PlanRefusal::Text(why),
        })?)
    };
    let answer = match answer {
        BoardAnswer::Planned(answer) => answer,
        BoardAnswer::Read(read) => {
            let engine = (app.document_state.board_engine(&board))
                .ok_or_else(|| "the board is not open".to_string())?;
            read.answer(&board, engine)
        }
    };
    // With nothing run the answer stands: a dry run keeps its own `changed`.
    Ok(match changed {
        Some(changed) => with_changed(answer, changed),
        None => answer,
    })
}

/// Run `commands` on `board` as one undo step named `label`. Whether they
/// changed it.
fn commit_board(
    app: &mut Signex,
    board: &Path,
    commands: Vec<BoardCommand>,
    label: Option<MessageId>,
) -> Result<bool, String> {
    let label = label.map(|id| t!(app.ui_state.i18n, id).into_string());
    let step = match &label {
        Some(label) => {
            let engine = (app.document_state.board_engine(board))
                .ok_or_else(|| "the board is not open".to_string())?;
            Some(CheckedStep {
                label,
                expected_revision: engine.revision(),
            })
        }
        None => None,
    };
    let patches = app
        .execute_board_commands(board, commands, step)
        .map_err(|error| error.to_string())?;
    if app.active_tab_path().as_deref() == Some(board) {
        app.refresh_pcb_highlight();
    }
    Ok(!patches.is_empty())
}

fn run_project(app: &mut Signex, plan: ProjectPlan) -> Result<Value, PlanRefusal> {
    if let Some(modules) = plan.modules {
        app.apply_project_modules(plan.project, &modules)
            .map_err(|why| PlanRefusal::Named(refused_why(why)))?;
    }
    Ok(plan.answer)
}

fn run_diagram(app: &mut Signex, plan: DiagramPlan) -> Result<Value, PlanRefusal> {
    Ok(app.edit_block_diagram(&plan.diagram, *plan.edit)?)
}

/// `answer` with `changed` as the run found it, not as the plan expected.
fn with_changed(mut answer: Value, changed: bool) -> Value {
    if let Some(slot) = answer.get_mut("changed") {
        *slot = changed.into();
    }
    answer
}
