//! The router of the commands that moved into the core
//! (`state/commands/`): the handler plans over the core's state, and each
//! kind of plan runs through the one commit that kind of document has.

use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::{Value, json};
use signex_engine::pcb::BoardCommand;
use signex_engine::{Command, EngineNotice, StepOrigin};
use signex_i18n::{I18n, t};
use signex_i18n_ids::{MessageId, Translatable};
use signex_types::project::RailProblem;

use super::agent_edits::{StepEdit, run_as_one_step, runs_old_on_a_copy};
use super::copper_findings::run_board_then_check;
use super::document_operands::named;
use super::footprint_sketch_operands::run_sketch_move;
use super::operand_handlers::{AppRoute, refused};
use super::placement_operands::{CallStep, OwnStep, Planned, RunShown, run_click, run_on_target};
use super::primitive_runs::{run_footprint, run_symbol};
use super::queries::run_core_query;
use super::request::admission_refusal;
use super::rich_note_operands::close_note_editor;
use super::sheet_sync_operands::write_child_ports;
use super::timing_operands::leaves_timing_drafts;
use super::window_values::{
    implied_board, indexed_names, linked_sheet, paste_facts, reuse_folders, sheets_above,
    view_grid_mm, with_window_values,
};
use super::{CommandArgs, CommandOutcome, Ran, operand_str};
use crate::app::Signex;
use crate::app::board_reuse::{reuse_block_refused, run_reuse_block};
use crate::app::core::call_context::{CallContext, ShownDesignators};
use crate::app::core::event::{Notice, NoticeLevel};
use crate::app::core::ports::admission::RunRight;
use crate::app::document::DocumentKey;
use crate::app::document_ids::DocumentEntry;
use crate::app::engine_notices::notice_line;
use crate::app::output_job::run_job_edit;
use crate::app::project_sheets::log_refusal;
use crate::app::project_tab::{
    font_problem_words, no_parts_words, part_not_found, run_checklist_plan, unread_refusal,
};
use crate::app::projector::{log_notice, log_notices};
use crate::app::rules_tab::{rules_refused, run_rules_plan};
use crate::app::runtime::designators::log_designator_refusal;
use crate::app::state::command_registry::CommandRoute;
use crate::app::state::commands::board::ReadBoard;
use crate::app::state::commands::board_part_swap::swap_refusal;
use crate::app::state::commands::checklist::problem_refusal;
use crate::app::state::commands::modules::refused_why;
use crate::app::state::commands::object_texts::DesignatorRefusal;
use crate::app::state::commands::project_data::rail_refused;
use crate::app::state::commands::properties::placed_answer;
use crate::app::state::commands::{
    AskedAs, BoardAnswer, BoardPlan, CommandCall, CommandPlan, CoreHandler, DiagramPlan,
    LayoutRulesPlan, NetClassPlan, PlanRefusal, ProjectAnswer, ProjectEdit, ProjectPlan,
    ReadObject, ReadSheet, SheetAnswer, SheetPlan, VariantRefusal,
};
use crate::app::state::copy_run::CopyRun;
use crate::app::state::pcb_edit::CheckedStep;
use crate::app::state::{ProjectId, lands_timing_source_first};
use crate::extension::EditKind;
use crate::keymap::AppCommandId;

/// What a command runs by.
#[derive(Clone, Copy)]
pub(super) enum RunBy<'a> {
    /// The right admission gave its request.
    Right(&'a RunRight),
    /// A preview's copy of the sheet: what runs on it is thrown away.
    Copy(&'a CopyRun),
}

/// Run `command` from its operands by `route`. The core asks what it runs by
/// where it plans; for any other route it is asked here.
pub(super) fn run_route(
    app: &mut Signex,
    (command, by): (&AppCommandId, RunBy<'_>),
    route: AppRoute,
    args: &CommandArgs,
) -> Ran {
    let is_core = matches!(route, CommandRoute::Core(_));
    if !is_core && let Some(refusal) = old_route_refusal(app, command, by) {
        return refusal;
    }
    match route {
        CommandRoute::GuiOnly
        | CommandRoute::Shell(None)
        | CommandRoute::Query(_)
        | CommandRoute::Outside(_) => refused(NOT_RUN),
        CommandRoute::Handler(handler) | CommandRoute::Shell(Some(handler)) => handler(app, args),
        CommandRoute::Core(handler) => run_core(app, (command, by), handler, args, None),
        CommandRoute::Report(report) => run_core_query(app, command, report, args),
    }
}

/// The refusal of a command the core does not plan, when it may not run: its
/// right is not for it, or a preview has no old handler for it.
fn old_route_refusal(app: &Signex, command: &AppCommandId, by: RunBy<'_>) -> Option<Ran> {
    match by {
        RunBy::Right(right) => {
            let refused = (app.document_state.admission).accept_run(right, command);
            let reason = admission_refusal(command, refused.err()?);
            Some((CommandOutcome::Disabled { reason }, Task::none()))
        }
        RunBy::Copy(_) => (!runs_old_on_a_copy(command)).then(|| refused(NOT_PREVIEWED)),
    }
}

/// The refusal of an edit a preview has no handler for.
const NOT_PREVIEWED: &str = "a preview does not run this edit";

/// The refusal of a command nothing runs from operands.
pub(super) const NOT_RUN: &str = "operands are declared but not run yet (#1934)";

/// Run a command of the core, planned `by` its right or a copy. `own_step` is
/// the transport of a request that is an undo step of its own on a sheet, and
/// that step's label. The typing run on the command's sheet ends before and
/// after it, also when it is refused; a command that does not aim at a sheet
/// leaves it (`leaves_typing_run`).
pub(super) fn run_core(
    app: &mut Signex,
    (command, by): (&AppCommandId, RunBy<'_>),
    handler: CoreHandler,
    args: &CommandArgs,
    own_step: Option<(StepOrigin, String)>,
) -> Ran {
    let args = &*with_window_values(app, command, args);
    let target = named(app, args);
    let sheet = command_sheet(app, args, &target).filter(|_| !leaves_typing_run(app, command));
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
        shown_designators: designators_in_view(app, command, args, sheet.as_deref()),
        implied_sheet: implied_sheet(app, args),
        indexed_names: indexed_names(app, command, &target),
        sheets_above: sheets_above(app, command, sheet.as_deref()),
        view_grid_mm: view_grid_mm(app, command),
        paste: paste_facts(app, command, sheet.as_deref()),
        reuse_folders: reuse_folders(app, command),
        implied_board: implied_board(app, command, args),
        linked_sheet: linked_sheet(app, command, args),
        from_view: args.context.from_view,
        rule_profiles: (command.as_str() == "rules_preset_apply")
            .then(|| app.told_rule_profiles())
            .flatten(),
        ..app.call_context(target)
    };
    let ran = plan_and_run(app, (command, by), handler, &call, args, own_step);
    if let Some(sheet) = &sheet {
        app.document_state.end_typing_run_on(sheet);
    }
    ran
}

/// Whose designators `sheet` shows, when `command` sets one and `sheet` is
/// the one in view. Only then: it walks what the open projects reach.
fn designators_in_view(
    app: &Signex,
    command: &AppCommandId,
    args: &CommandArgs,
    sheet: Option<&Path>,
) -> Option<ShownDesignators> {
    let sets_one = command.as_str() == "set_object_text"
        && operand_str(args, "field").is_some_and(|field| field.trim() == "designator");
    sheet
        .filter(|sheet| sets_one && app.document_state.active_path.as_deref() == Some(*sheet))
        .map(|sheet| app.shown_designators(sheet))
}

/// Whether the typing run on the sheet `command` names, or on the one in
/// view, goes on: these name a sheet only to find its project, or edit
/// nothing. A command aimed at the sheet ends the run, also when it is refused
/// (docs/DECISIONS.md, 2027-01-02).
fn leaves_typing_run(app: &Signex, command: &AppCommandId) -> bool {
    matches!(
        command.as_str(),
        "add_module_members"
            | "clear_preview"
            | "create_module"
            | "delete_module"
            | "project_add_checklist_item"
            | "project_duplicate_variant"
            | "project_export_checklist_csv"
            | "project_remove_checklist_item"
            | "project_reset_checklist"
            | "project_run_checklist"
            | "project_set_board_coordinate_limit"
            | "project_set_checklist_item"
            | "project_set_checklist_state"
            | "project_set_variant_alternate"
            | "project_set_variant_fit"
            | "project_set_variant_override"
            | "project_start_checklist"
            | "rules_preset_apply"
            | "set_net_drawing_policy"
    ) || !takes_document(app, command)
}

/// Whether `command` can name its document. One that cannot (an Export Job's,
/// named by `path`) edits no sheet, the one in view included.
pub(super) fn takes_document(app: &Signex, command: &AppCommandId) -> bool {
    (app.commands.row(command.as_str())).is_some_and(|row| {
        row.operands
            .iter()
            .any(|operand| operand.name == "document")
    })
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
    (command, by): (&AppCommandId, RunBy<'_>),
    handler: CoreHandler,
    call: &CommandCall,
    args: &CommandArgs,
    own_step: Option<(StepOrigin, String)>,
) -> Ran {
    let (docs, operands) = (&app.document_state, &args.operands.values);
    let planned = match by {
        RunBy::Right(right) => handler.plan(right, docs, command, call, operands),
        RunBy::Copy(copy) => handler.plan_on_copy(copy, docs, call, operands),
    };
    if matches!(planned, Err(PlanRefusal::DiagramNotOpen(_)))
        && let Some(waiting) = app.open_diagram_first(command.as_str(), args)
    {
        return waiting;
    }
    // What a run starts in the background: a footprint's, the check a board
    // edit is answered after, the read of a DXF file, the write of an Export
    // Job's file, or the file work of a design checklist.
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
        CommandPlan::ChildPorts(plan) => {
            let parent = plan.parent.clone();
            let names_document = args.operand("document").is_some();
            let (outcome, task) = run_grouped(app, &parent, own_step, names_document, |app| {
                write_child_ports(app, plan, &call.ids)
            });
            started = task;
            Ok(outcome)
        }
        CommandPlan::SheetWithImage { plan, picked } => {
            let outcome = run_sheet(app, plan, own_step, args.operand("document").is_some())?;
            app.document_state.note_image_copy(&picked);
            Ok(outcome)
        }
        CommandPlan::RelinkImages(plan) => {
            let target = plan.target.clone();
            let names_document = args.operand("document").is_some();
            let (outcome, task) = run_grouped(app, &target, own_step, names_document, |app| {
                app.run_relink(plan)
            });
            started = task;
            Ok(outcome)
        }
        CommandPlan::NoteSource { plan, note } => {
            let outcome = run_sheet(app, plan, own_step, args.operand("document").is_some())?;
            close_note_editor(app, note);
            Ok(outcome)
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
        CommandPlan::PartSwap(plan) => {
            let kind = plan.kind;
            app.run_part_swap(plan)
                .map(CommandOutcome::Answered)
                .map_err(|why| swap_refusal(kind, why))
        }
        CommandPlan::ReuseBlock(plan) => Ok(CommandOutcome::Answered(run_reuse_block(app, plan)?)),
        CommandPlan::ImportDxf(plan) => {
            let (outcome, read) = app.start_dxf_import(command, args, plan);
            started = read;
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
        CommandPlan::SketchMove(plan) => {
            let (outcome, solve) = run_sketch_move(app, (command, args), plan)?;
            started = solve;
            Ok(outcome)
        }
        CommandPlan::Job(plan) => {
            let (outcome, write) = run_job_edit(app, command, args, plan);
            started = write;
            Ok(outcome)
        }
        CommandPlan::Checklist(plan) => {
            let (outcome, task) = run_checklist_plan(app, command, args, plan);
            started = task;
            Ok(outcome)
        }
    });
    match ran {
        Ok(outcome) => (outcome, started),
        Err(refusal) => refuse(app, refusal, args.context.from_view),
    }
}

/// Run `write`, which makes its own group of sheet changes, when the sheet at
/// `sheet` takes an edit, and answer it. `names_document`: the call named that
/// sheet, which need not be the one edits go to. The sheets `write` brings in
/// join the step of a request (`own_step`).
fn run_grouped(
    app: &mut Signex,
    sheet: &Path,
    own_step: Option<(StepOrigin, String)>,
    names_document: bool,
    write: impl FnOnce(&mut Signex) -> Result<Value, String>,
) -> Ran {
    let on_target = |app: &mut Signex| {
        run_on_target(app, RunShown::COMMAND, |app| {
            Ok(Planned {
                commands: Vec::new(),
                kept: write(app)?,
                step: None,
            })
        })
    };
    let run = |app: &mut Signex| {
        let landed = if names_document {
            app.on_edit_target(sheet, on_target)
        } else {
            on_target(app)
        };
        landed.map_or_else(refused, |landed| {
            (CommandOutcome::Answered(landed.kept), Task::none())
        })
    };
    match own_step {
        Some(step) => run_as_one_step(app, sheet, step, StepEdit::InStep(Box::new(run))),
        None => run(app),
    }
}

/// Say why the command did nothing. `from_view`: a view of the person's runs
/// it (`InvocationContext::from_view`).
fn refuse(app: &mut Signex, refusal: PlanRefusal, from_view: bool) -> Ran {
    match refusal {
        PlanRefusal::Text(reason) => refused(reason),
        PlanRefusal::Rules(refusal) => rules_refused(refusal),
        PlanRefusal::Variants(refusal) => variant_refused(refusal),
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
        PlanRefusal::Warned { warned_as, reason } => {
            if !from_view {
                let warned = warned_as.arg("why", reason.as_str());
                let line = Notice::new(NoticeLevel::Warning, warned);
                log_notice(&app.ui_state.i18n, &line);
            }
            refused(reason)
        }
        PlanRefusal::ReuseBlock(not) => {
            let not = reuse_block_refused(app, not);
            // The menu says it in Messages, with the reader's own text.
            refused(if from_view { not.said } else { not.why })
        }
        PlanRefusal::ChildReference { refusal, reason } => {
            log_refusal(&refusal);
            refused(reason)
        }
        PlanRefusal::Designator(refusal) => {
            if let DesignatorRefusal::PlacementUnknown(why) = refusal {
                log_designator_refusal(why);
            }
            refused(refusal.reason())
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
                    app.document_state.take_unsettled();
                    refused(barred)
                }
            }
        }
    }
}

/// A refusal of a variant edit, in the words of the Variant Manager.
fn variant_refused(refusal: VariantRefusal) -> Ran {
    match refusal {
        VariantRefusal::PartsNotRead(why) => refused(no_parts_words(&I18n::en_us(), &why)),
        VariantRefusal::PartNotFound { designator, unread } => {
            let reason = part_not_found(designator, &unread);
            (CommandOutcome::Disabled { reason }, Task::none())
        }
        VariantRefusal::SheetsUnread { edit, unread } => {
            let reason = unread_refusal(edit, &unread);
            (CommandOutcome::Disabled { reason }, Task::none())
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
            keeps: match &answer {
                SheetAnswer::Object(object) => Some(object.item),
                _ => None,
            },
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
        SheetAnswer::Object(ReadObject { item, adds }) => {
            let engine = (app.document_state.engines.get(&sheet))
                .ok_or_else(|| "the sheet is not open".to_string())?;
            let mut answer = placed_answer(engine.document(), item)?;
            let word = |notice: &EngineNotice| notice_line(&I18n::en_us(), notice);
            adds(engine.document(), &landed.notices, &word, &mut answer);
            CommandOutcome::Answered(answer)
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
    let docs = &app.document_state;
    let id = project;
    let project =
        || (docs.project_by_id(project)).ok_or_else(|| "the project is no longer open".to_string());
    Ok(match answer {
        ProjectAnswer::Planned(answer) => answer,
        ProjectAnswer::Checklist { user, adds_item } => {
            docs.checklist_edit_answer(id, &user, changed, adds_item)
        }
        ProjectAnswer::Read(read) => {
            let mut answer = read(docs, project()?);
            if let Value::Object(fields) = &mut answer {
                fields.insert("changed".into(), changed.into());
            }
            answer
        }
        ProjectAnswer::Variant(answer) => answer.of(docs, project()?, changed),
    })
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
        ProjectEdit::Checklist(command) => (app.apply_project_checklist(project, &command))
            .map_err(|problem| PlanRefusal::Named(problem_refusal(&problem))),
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
