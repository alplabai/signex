//! The router of the commands that moved into the core
//! (`state/commands/`): the handler plans over the core's state, and each
//! kind of plan runs through the one commit that kind of document has.

use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::{Value, json};
use signex_engine::pcb::BoardCommand;
use signex_engine::{Command, StepOrigin};
use signex_i18n::t;
use signex_i18n_ids::{MessageId, Translatable};
use signex_types::project::RailProblem;

use super::copper_findings::run_board_then_check;
use super::document_operands::named;
use super::operand_handlers::{AppRoute, refused};
use super::placement_operands::{CallStep, OwnStep, Planned, RunShown, run_click, run_on_target};
use super::primitive_runs::{run_footprint, run_symbol};
use super::queries::run_core_query;
use super::timing_operands::leaves_timing_drafts;
use super::window_values::with_window_values;
use super::{CommandArgs, CommandOutcome, Ran};
use crate::app::Signex;
use crate::app::core::call_context::CallContext;
use crate::app::core::event::{Notice, NoticeLevel};
use crate::app::document::DocumentKey;
use crate::app::document_ids::DocumentEntry;
use crate::app::project_sheets::log_refusal;
use crate::app::project_tab::font_problem_words;
use crate::app::projector::{log_notice, log_notices};
use crate::app::rules_tab::{rule_refusal, run_rules_plan};
use crate::app::state::command_registry::CommandRoute;
use crate::app::state::commands::board::ReadBoard;
use crate::app::state::commands::modules::refused_why;
use crate::app::state::commands::project_data::rail_refused;
use crate::app::state::commands::{
    AskedAs, BoardAnswer, BoardPlan, CommandCall, CommandPlan, CoreHandler, DiagramPlan,
    LayoutRulesPlan, NetClassPlan, PlanRefusal, ProjectAnswer, ProjectEdit, ProjectPlan, ReadSheet,
    SheetAnswer, SheetPlan,
};
use crate::app::state::pcb_edit::CheckedStep;
use crate::app::state::{ProjectId, lands_timing_source_first};
use crate::extension::EditKind;
use crate::keymap::AppCommandId;

/// Run `command` from its operands by `route`.
pub(super) fn run_route(
    app: &mut Signex,
    command: &AppCommandId,
    route: AppRoute,
    args: &CommandArgs,
) -> Ran {
    match route {
        CommandRoute::GuiOnly
        | CommandRoute::Shell(None)
        | CommandRoute::Query(_)
        | CommandRoute::Outside(_) => refused(NOT_RUN),
        CommandRoute::Handler(handler) | CommandRoute::Shell(Some(handler)) => handler(app, args),
        CommandRoute::Core(handler) => run_core(app, command, handler, args, None),
        CommandRoute::Report(report) => run_core_query(app, command, report, args),
    }
}

/// The refusal of a command nothing runs from operands.
pub(super) const NOT_RUN: &str = "operands are declared but not run yet (#1934)";

/// Run a command of the core. `own_step` is the transport of a request that is
/// an undo step of its own on a sheet, and that step's label. The typing run
/// on the command's sheet ends before and after it, also when it is refused;
/// a command that edits no sheet leaves it.
pub(super) fn run_core(
    app: &mut Signex,
    command: &AppCommandId,
    handler: CoreHandler,
    args: &CommandArgs,
    own_step: Option<(StepOrigin, String)>,
) -> Ran {
    let args = &*with_window_values(app, command, args);
    let target = named(app, args);
    let sheet = command_sheet(app, args, &target).filter(|_| command.as_str() != "clear_preview");
    if let Some(sheet) = &sheet {
        app.document_state.end_typing_run_on(sheet);
        if lands_timing_source_first(command.as_str()) && !leaves_timing_drafts(app, command, sheet)
        {
            app.commit_timing_drafts_where(&|drafted: &Path| drafted == sheet);
        }
    }
    let person_busy = (sheet.as_deref())
        .filter(|_| !args.context.from_view)
        .and_then(|sheet| app.person_busy_on(sheet))
        .map(str::to_string);
    let call = CallContext {
        person_busy,
        implied_sheet: implied_sheet(app, args),
        ..app.call_context(target)
    };
    let ran = plan_and_run(app, command, handler, &call, args, own_step);
    if let Some(sheet) = &sheet {
        app.document_state.end_typing_run_on(sheet);
    }
    ran
}

/// The sheet edits go to when the call names no `document`. The shell picks
/// it, so the call the core plans for says it.
fn implied_sheet(app: &Signex, args: &CommandArgs) -> Option<PathBuf> {
    if args.operand("document").is_some() {
        return None;
    }
    app.document_state.edit_path().map(Path::to_path_buf)
}

/// The sheet a command acts on: the one its `document` names, or without one
/// the sheet edits go to.
fn command_sheet(
    app: &Signex,
    args: &CommandArgs,
    target: &Result<DocumentEntry, String>,
) -> Option<PathBuf> {
    if args.operand("document").is_none() {
        return implied_sheet(app, args);
    }
    let entry = target.as_ref().ok()?;
    match &entry.key {
        Some(DocumentKey::Schematic(path)) => Some(path.clone()),
        _ => None,
    }
}

fn plan_and_run(
    app: &mut Signex,
    command: &AppCommandId,
    handler: CoreHandler,
    call: &CommandCall,
    args: &CommandArgs,
    own_step: Option<(StepOrigin, String)>,
) -> Ran {
    let planned = handler(&app.document_state, call, &args.operands.values);
    if matches!(planned, Err(PlanRefusal::DiagramNotOpen(_)))
        && let Some(waiting) = app.open_diagram_first(command.as_str(), args)
    {
        return waiting;
    }
    // What a run starts in the background: a footprint's, or the check a
    // board edit is answered after.
    let mut started = Task::none();
    let ran = planned.and_then(|plan| match plan {
        CommandPlan::Sheet(plan) => {
            run_sheet(app, plan, own_step, args.operand("document").is_some())
        }
        CommandPlan::SheetSaidAs { plan, refused_as } => {
            run_sheet(app, plan, own_step, args.operand("document").is_some()).map_err(|reason| {
                PlanRefusal::SaidAs {
                    refused_as,
                    reason: Box::new(reason),
                }
            })
        }
        CommandPlan::ClearPreview(sheet) => {
            let cleared = app.document_state.clear_preview_at(&sheet);
            Ok(CommandOutcome::Answered(json!({ "cleared": cleared })))
        }
        CommandPlan::Board(plan) => run_board(app, plan)
            .map(|answer| answer.map_or(CommandOutcome::Ran, CommandOutcome::Answered)),
        CommandPlan::BoardThenCheck(plan) => {
            let (outcome, check) = run_board_then_check(app, command, args, plan)?;
            started = check;
            Ok(outcome)
        }
        CommandPlan::Project(plan) => run_project(app, plan).map(CommandOutcome::Answered),
        CommandPlan::LayoutRules(plan) => run_layout_rules(app, plan).map(CommandOutcome::Answered),
        CommandPlan::Diagram(plan) => run_diagram(app, plan).map(CommandOutcome::Answered),
        CommandPlan::ClassPick(plan) => (app.run_class_pick(plan))
            .map(|()| CommandOutcome::Ran)
            .map_err(PlanRefusal::Text),
        CommandPlan::NetClasses(NetClassPlan { board, command }) => Ok(CommandOutcome::Answered(
            app.edit_board_net_classes(&board, *command)?,
        )),
        CommandPlan::DrcRules(plan) => Ok(CommandOutcome::Answered(run_rules_plan(app, plan)?)),
        CommandPlan::Symbol(plan) => run_symbol(app, plan).map(CommandOutcome::Answered),
        CommandPlan::Footprint(plan) => {
            let (answer, task) = run_footprint(app, plan);
            started = task;
            Ok(CommandOutcome::Answered(answer))
        }
    });
    match ran {
        Ok(outcome) => (outcome, started),
        Err(refusal) => refuse(app, refusal, args.context.from_view),
    }
}

/// Say why the command did nothing. `from_view`: a view of the person's runs
/// it (`InvocationContext::from_view`).
fn refuse(app: &mut Signex, refusal: PlanRefusal, from_view: bool) -> Ran {
    match refusal {
        PlanRefusal::Text(reason) => refused(reason),
        PlanRefusal::Rules(refusal) => refused(rule_refusal(refusal)),
        PlanRefusal::Named(reason) | PlanRefusal::DiagramNotOpen(reason) => {
            (CommandOutcome::Disabled { reason }, Task::none())
        }
        PlanRefusal::SaidAs { refused_as, reason } => match refuse(app, *reason, from_view) {
            (CommandOutcome::Disabled { reason }, task) => {
                let reason = refused_as.arg("why", reason.render(&app.ui_state.i18n));
                if !from_view {
                    let line = Notice::new(NoticeLevel::Warning, reason.clone());
                    log_notice(&app.ui_state.i18n, &line);
                }
                (CommandOutcome::Disabled { reason }, task)
            }
            ran => ran,
        },
        PlanRefusal::ChildReference { refusal, reason } => {
            log_refusal(&refusal);
            refused(reason)
        }
        PlanRefusal::OnEditor { path, reason } => match app.editor_edit_refusal(&path) {
            Some(barred) => refused(barred),
            None => refuse(app, *reason, from_view),
        },
        PlanRefusal::OnProject { project, reason } => {
            match app.refuse_if_project_leased(project, EditKind::Edit) {
                Some(held) => refused(held),
                None => refuse(app, *reason, from_view),
            }
        }
        PlanRefusal::OnSheet { sheet, reason } => {
            let admitted = app.on_edit_target(&sheet, |app| {
                run_on_target(app, RunShown::COMMAND, |_| Ok(work(Vec::new(), None)))
            });
            match admitted {
                Ok(_) => refuse(app, *reason, from_view),
                Err(barred) => {
                    // The sheet takes no edit whatever the project's closed
                    // sheets hold, so they are not read for it.
                    app.document_state.take_project_wanted();
                    refused(barred)
                }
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
) -> Result<CommandOutcome, PlanRefusal> {
    let SheetPlan {
        sheet,
        commands,
        answer,
        shown,
        asked,
        mut notices,
    } = plan;
    let has_commands = !commands.is_empty();
    let step = own_step.map(|(transport, label)| {
        OwnStep::Request(Box::new(CallStep {
            call: app.call_context(sheet.clone()),
            transport,
            label,
            notices: std::mem::take(&mut notices),
        }))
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
    if landed.changed || !has_commands {
        log_notices(&app.ui_state.i18n, &notices);
    }
    Ok(match answer {
        SheetAnswer::Ran => CommandOutcome::Ran,
        SheetAnswer::Planned(answer) => {
            CommandOutcome::Answered(with_changed(answer, landed.changed))
        }
        SheetAnswer::Read(ReadSheet(read)) => {
            let engine = (app.document_state.engines.get(&sheet))
                .ok_or_else(|| "the sheet is not open".to_string())?;
            CommandOutcome::Answered(read(engine.document(), &landed.notices, landed.changed))
        }
    })
}

/// Run `plan` as one undo step. What it answers, or `None` when it only ran.
pub(super) fn run_board(app: &mut Signex, plan: BoardPlan) -> Result<Option<Value>, PlanRefusal> {
    let BoardPlan {
        board,
        commands,
        label,
        refused_as,
        logs_refusal,
        answer,
        notices,
    } = plan;
    let changed = if commands.is_empty() {
        None
    } else {
        let ran = commit_board(app, &board, commands, label);
        Some(ran.map_err(|why| match refused_as {
            Some(id) => {
                let reason = Translatable::new(id).arg("why", why);
                if logs_refusal {
                    let line = Notice::new(NoticeLevel::Warning, reason.clone());
                    log_notice(&app.ui_state.i18n, &line);
                }
                PlanRefusal::Named(reason)
            }
            None => PlanRefusal::Text(why),
        })?)
    };
    if changed != Some(false) {
        log_notices(&app.ui_state.i18n, &notices);
    }
    Ok(match answer {
        // With nothing run the answer stands: a dry run keeps its own `changed`.
        BoardAnswer::Planned(answer) => Some(match changed {
            Some(changed) => with_changed(answer, changed),
            None => answer,
        }),
        BoardAnswer::Read(ReadBoard(read)) => {
            let engine = (app.document_state.board_engine(&board))
                .ok_or_else(|| "the board is not open".to_string())?;
            Some(read(&board, engine, changed.unwrap_or(false)))
        }
        BoardAnswer::Ran => None,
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
    let before = app.drc_waiver_step_start(board);
    let patches = app
        .execute_board_commands(board, commands, step)
        .map_err(|error| error.to_string())?;
    // A step of the waivers or the layout plan alone leaves the DRC run
    // current, as its undo does; so does a waiver stored again as it was.
    app.keep_drc_over_run(board, before, &patches);
    if app.active_tab_path().as_deref() == Some(board) {
        app.refresh_pcb_highlight();
    }
    Ok(!patches.is_empty())
}

fn run_project(app: &mut Signex, plan: ProjectPlan) -> Result<Value, PlanRefusal> {
    let ProjectPlan {
        project,
        edit,
        answer,
    } = plan;
    let changed = match edit {
        Some(edit) => run_project_edit(app, project, edit)?,
        None => false,
    };
    let read = match answer {
        ProjectAnswer::Planned(answer) => return Ok(answer),
        ProjectAnswer::Read(read) => read,
    };
    let docs = &app.document_state;
    let project =
        (docs.project_by_id(project)).ok_or_else(|| "the project is no longer open".to_string())?;
    let mut answer = read(docs, project);
    if let Value::Object(fields) = &mut answer {
        fields.insert("changed".into(), changed.into());
    }
    Ok(answer)
}

fn run_layout_rules(app: &mut Signex, plan: LayoutRulesPlan) -> Result<Value, PlanRefusal> {
    if let Some(rules) = plan.rules {
        app.replace_rules_of(plan.project, Some(*rules), true)
            .map_err(|why| PlanRefusal::Named(refused_why(why)))?;
    }
    Ok(plan.answer)
}

/// Run `edit` as one step of the project's history. Whether it changed the
/// project.
fn run_project_edit(
    app: &mut Signex,
    project: ProjectId,
    edit: ProjectEdit,
) -> Result<bool, PlanRefusal> {
    match edit {
        ProjectEdit::Modules(command) => (app.apply_project_modules(project, &command))
            .map_err(|why| PlanRefusal::Named(refused_why(why))),
        ProjectEdit::Section(command) => {
            // A held project is a refusal, not an edit that changed nothing
            // (#3743).
            if let Some(held) = app.refuse_if_project_leased(project, EditKind::Edit) {
                return Err(held.into());
            }
            (app.apply_project_section(project, &command))
                .map_err(|problem| problem.to_string().into())
        }
        ProjectEdit::Requirement(command) => (app.apply_project_requirement(project, &command))
            .map_err(|problem| problem.to_string().into()),
        ProjectEdit::Rail(command) => {
            (app.apply_project_rail(project, &command)).map_err(|problem| match problem {
                // Said as the other edits of a held project say it.
                RailProblem::Held(line) => PlanRefusal::Text(line),
                problem => rail_refused(problem.to_string()),
            })
        }
        ProjectEdit::Font(command) => (app.apply_project_font(project, &command))
            .map_err(|problem| PlanRefusal::Named(font_problem_words(&problem))),
    }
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
