//! How an edit from operands runs on its sheet (#2155). The placements of one
//! object, a wire run and a bus run are planned in the core
//! (`state/commands/placements.rs`, `wires.rs`). Nothing click-only
//! follows an edit from operands: no tool arming or reset, no
//! repeat-placement memory, no wire continuation, no shape anchor.
//!
//! The points are explicit input in mm and are not snapped: one the snap would
//! move is refused, so nothing lands off the grid silently. The snap is the
//! edited sheet's own grid with snapping and hotspot capture always on, never
//! the person's view grid or snap settings (#2874). A point
//! may instead be a pin reference, `R1.2`, which is the pin's tip on the sheet
//! the edit targets, on or off the grid (#2199). What the operands do not name
//! comes from the project defaults, never from the person's pre-placement form
//! (#2326). A wire or bus run bends by its `corner`; left out, `window_values`
//! fills in the window's draw mode.

use std::path::Path;

use iced::Task;
use signex_engine::{Command, EngineNotice, StepOrigin};
use signex_types::schematic::{Point, SelectedItem};

use super::{CommandArgs, CommandOutcome, OperandValue, Ran};
use crate::app::Signex;
use crate::app::core::call_context::CallContext;
use crate::app::core::event::Notice;
use crate::app::handlers::placement_session::{placed_symbols, warn_of_placed_versions};
use crate::app::mutation_gateway::MutationOutcome;
use crate::app::projector::{RefreshScope, log_notice, log_notices};
pub(crate) use crate::app::state::commands::RunShown;
use crate::app::state::sheet_change::{CommandsRun, LandedStep, OneCommand, StepEnd};
use crate::extension::EditKind;

/// One edit from operands (#2155, #2199) on the sheet the edit targets: the
/// named `document`, else the active sheet. `edit` is told which one and never
/// works it out again. Refused with the reason when no schematic is open, the
/// sheet is read-only, or `edit` refuses.
pub(super) fn run_edit_on_sheet(
    app: &mut Signex,
    args: &CommandArgs,
    edit: impl FnOnce(&mut Signex, &Path) -> Result<CommandOutcome, String>,
) -> Ran {
    run_on_document(app, args, |app| {
        let ran = run_on_target_sheet(app, RunShown::COMMAND, |app, sheet| {
            edit(app, sheet).map(|kept| Planned {
                commands: Vec::new(),
                kept,
                step: None,
            })
        });
        ran.map(|landed| landed.kept)
    })
}

/// `run` on the active sheet, or on the sheet `document` names (#2199): the
/// edit target is that sheet for the length of the run, as an agent's edit
/// list sets it, so pin references, the checks, the commit, undo and dirty all
/// go to it and never to the active tab. The target and the repaint it owes
/// are put back on every path, a refusal included; no tab or focus changes.
pub(super) fn run_on_document(
    app: &mut Signex,
    args: &CommandArgs,
    run: impl FnOnce(&mut Signex) -> Result<CommandOutcome, String>,
) -> Ran {
    let ran = if args.operand("document").is_some() {
        super::document_operands::named_sheet(app, args, "a placement")
            .and_then(|path| app.on_edit_target(&path, run))
    } else {
        run(app)
    };
    let outcome = match ran {
        Ok(outcome) => outcome,
        Err(reason) => CommandOutcome::disabled(reason),
    };
    (outcome, Task::none())
}

impl Signex {
    /// Run `edit` with the sheet at `path` as the edit target, as an agent's
    /// edit list sets it: the checks, the commit, undo and dirty go to that
    /// sheet, never to the active tab. The target and the repaint it owes
    /// are put back on every path; no tab or focus changes.
    pub(crate) fn on_edit_target<T>(
        &mut self,
        path: &std::path::Path,
        edit: impl FnOnce(&mut Self) -> T,
    ) -> T {
        on_edit_target(self, path, edit)
    }
}

fn on_edit_target<T>(
    app: &mut Signex,
    path: &std::path::Path,
    edit: impl FnOnce(&mut Signex) -> T,
) -> T {
    let turn = app.document_state.begin_edit_target(path);
    let out = edit(app);
    let events = app.document_state.finish_edit_target(turn);
    app.project_events(events, RefreshScope::Sheet);
    out
}

/// What a handler wants done on the edit target: the engine commands the core
/// runs for it, one undo step, and what it keeps for its answer. A handler
/// that still edits by itself returns no commands.
pub(crate) struct Planned<T> {
    pub commands: Vec<Command>,
    pub kept: T,
    /// Set when the commands are an undo step of their own whatever their
    /// number.
    pub step: Option<OwnStep>,
}

/// Whose undo step a handler's commands are.
pub(crate) enum OwnStep {
    /// A request's. Only the router of the core's commands says so
    /// (`core_route.rs`).
    Request(Box<CallStep>),
    /// A batch's, also when the list holds one command: a locked object is
    /// skipped and named, not refused, and a typed value joins no typing run.
    Batch,
    /// Nobody's: one command of the maintenance a sheet gets as it loads,
    /// which leaves no undo step and is no input to replay.
    Unrecorded,
}

/// The undo step a request's commands are: the call they are planned for, the
/// transport the request came over, and the label the step is recorded under.
pub(crate) struct CallStep {
    pub call: CallContext,
    pub transport: StepOrigin,
    pub label: String,
    /// Said before the step's own line; not when the run changed nothing.
    pub notices: Vec<Notice>,
    /// The object the answer is about: a step that leaves the sheet without
    /// it is taken back.
    pub keeps: Option<SelectedItem>,
}

/// What a run left: what the handler kept, what the engine said, and whether
/// the sheet changed.
pub(crate) struct Landed<T> {
    pub kept: T,
    pub notices: Vec<EngineNotice>,
    pub changed: bool,
}

/// Run what a Properties row planned. A row names the lock, the channel view
/// and the lease before a read-only sheet, which [`run_on_target`] asks
/// about first.
pub(crate) fn run_from_row<T>(
    app: &mut Signex,
    planned: Planned<T>,
) -> Result<(T, Vec<EngineNotice>), String> {
    run_click(app, RunShown::COMMAND, planned).map(|landed| (landed.kept, landed.notices))
}

/// Run what a click or a Properties row planned, shown as `shown`: the
/// channel view and the lease are named before a read-only sheet.
pub(crate) fn run_click<T>(
    app: &mut Signex,
    shown: RunShown,
    planned: Planned<T>,
) -> Result<Landed<T>, String> {
    // Both ask about the one sheet; with none open, the run below refuses.
    let sheet = app.document_state.edit_path().map(Path::to_path_buf);
    let barred = sheet.and_then(|sheet| {
        app.refuse_if_channel_view_at(&sheet)
            .or_else(|| app.refuse_if_leased(&sheet, EditKind::Edit))
    });
    match barred {
        Some(reason) => Err(reason),
        None => run_on_target(app, shown, |_| Ok(planned)),
    }
}

/// A placement on the edit target. One that asked for commands and placed
/// nothing answers `nothing`, whatever barred it: the reason is in Messages.
pub(super) fn run_placement<T>(
    app: &mut Signex,
    shown: RunShown,
    nothing: &str,
    plan: impl FnOnce(&mut Signex, &Path) -> Result<Planned<T>, String>,
) -> Result<T, String> {
    let mut asked = false;
    let ran = run_on_target_sheet(app, shown, |app, sheet| {
        let planned = plan(app, sheet)?;
        asked = !planned.commands.is_empty();
        Ok(planned)
    });
    match ran {
        Ok(landed) if landed.changed || !asked => Ok(landed.kept),
        Err(reason) if !asked => Err(reason),
        Ok(_) | Err(_) => Err(nothing.to_string()),
    }
}

/// [`run_on_target`], for a plan that needs its sheet: `plan` is told which
/// one it is and does not ask again.
pub(super) fn run_on_target_sheet<T>(
    app: &mut Signex,
    shown: RunShown,
    plan: impl FnOnce(&mut Signex, &Path) -> Result<Planned<T>, String>,
) -> Result<Landed<T>, String> {
    let sheet = app.document_state.edit_path().map(Path::to_path_buf);
    run_on_target(app, shown, |app| {
        let sheet = sheet.ok_or("no schematic is open")?;
        plan(app, &sheet)
    })
}

/// Ask `plan` what to do on the edit target, if the core admits an edit there
/// and no extension holds the sheet, and run its commands, shown as `shown`.
/// Answers what the handler kept and what the run did. The core's refusals and
/// the lease's are in Messages when this returns; `plan`'s own are not.
///
/// The edit target is read once, here, and handed to the core as an argument.
pub(crate) fn run_on_target<T>(
    app: &mut Signex,
    shown: RunShown,
    plan: impl FnOnce(&mut Signex) -> Result<Planned<T>, String>,
) -> Result<Landed<T>, String> {
    let sheet = app.document_state.edit_path().map(Path::to_path_buf);
    let path = match app.document_state.admit_edit(sheet) {
        Ok(path) => path,
        Err(refusal) => {
            if let Some(notice) = &refusal.notice {
                log_notice(&app.ui_state.i18n, notice);
            }
            return Err(refusal.reason);
        }
    };
    if let Some(reason) = app.refuse_if_leased(&path, EditKind::Edit) {
        return Err(reason);
    }
    let Planned {
        commands,
        kept,
        step,
    } = plan(app)?;
    // A request's step lands without commands too: it takes a group id.
    if commands.is_empty() && !matches!(step, Some(OwnStep::Request(_))) {
        return Ok(Landed {
            kept,
            notices: Vec::new(),
            changed: false,
        });
    }
    debug_assert_eq!(
        app.document_state.edit_path(),
        Some(path.as_path()),
        "a plan that returns commands leaves the edit target as it was"
    );
    // A channel tab of a repeated sheet is a compiled view (#1279).
    if !commands.is_empty()
        && let Some(reason) = app.refuse_if_channel_view_at(&path)
    {
        return Err(reason);
    }
    let recorded = (!matches!(step, Some(OwnStep::Unrecorded)))
        .then(|| app.sheet_edit_to_record(&commands))
        .flatten();
    let asked_nothing = commands.is_empty();
    let placed = (shown.warns_of_versions).then(|| placed_symbols(&commands));
    let failure = shown.failure;
    let (run, end) = match &step {
        Some(OwnStep::Request(step)) => {
            let CallStep {
                call,
                transport,
                keeps,
                ..
            } = &**step;
            (app.document_state).run_call_commands(call, *transport, commands, failure, *keeps)
        }
        shell_step => {
            let one = match shell_step {
                Some(OwnStep::Batch) => OneCommand::Batch,
                Some(OwnStep::Unrecorded) => OneCommand::Unrecorded(failure),
                None | Some(OwnStep::Request(_)) => OneCommand::Alone(failure),
            };
            let run = (app.document_state).run_edit_commands(&path, commands, one);
            (run, None)
        }
    };
    let changed = run.outcome == MutationOutcome::Changed;
    let (notices, landed_step) = show_run(app, shown, run, end)?;
    if changed && let Some(commands) = recorded {
        app.note_sheet_edit(commands);
    }
    if changed && let Some(placed) = &placed {
        warn_of_placed_versions(app, &path, placed);
    }
    if shown.checks_fonts {
        app.report_missing_fonts(&path);
    }
    if let Some(OwnStep::Request(step)) = step {
        if changed || asked_nothing {
            log_notices(&app.ui_state.i18n, &step.notices);
        }
        if let Some(landed) = landed_step {
            super::agent_edits::show_landed_step(app, landed, step.label);
        }
    }
    Ok(Landed {
        kept,
        notices,
        changed,
    })
}

/// Show, as `shown`, what the core's run of a handler's commands did: what the
/// engine said of it, or why nothing changed. `end` is the end of the run's
/// own step: one that landed is handed back, for the caller to show last.
pub(super) fn show_run(
    app: &mut Signex,
    shown: RunShown,
    run: CommandsRun,
    end: Option<StepEnd>,
) -> Result<(Vec<EngineNotice>, Option<LandedStep>), String> {
    let scope = RefreshScope::ActiveCanvas {
        clear_overlay: shown.clear_overlay,
        update_selection_info: shown.update_selection_info,
    };
    app.project_events(run.events, scope);
    let landed = match end {
        Some(StepEnd::Landed(landed)) => Some(landed),
        // What a refused landing took back is shown on its own sheet, which
        // need not be the active one.
        Some(StepEnd::Refused(refused)) => {
            app.project_events(refused.events, RefreshScope::Sheet);
            None
        }
        Some(StepEnd::RolledBack) | None => None,
    };
    if run.outcome == MutationOutcome::Failed {
        let refusal = run.refusal;
        return Err(refusal.unwrap_or_else(|| "the engine refused the edit".into()));
    }
    Ok((run.notices, landed))
}

pub(super) fn text(args: &CommandArgs, name: &str) -> Result<String, String> {
    match args.operand(name) {
        Some(OperandValue::Text(value)) => Ok(value.clone()),
        _ => Err(format!("operand `{name}` is missing")),
    }
}

impl Signex {
    /// The point operand `name`, refused when off the grid of `sheet`.
    pub(super) fn grid_point(
        &self,
        sheet: &Path,
        args: &CommandArgs,
        name: &str,
    ) -> Result<Point, String> {
        grid_point(self, sheet, args, name)
    }
}

fn grid_point(app: &Signex, sheet: &Path, args: &CommandArgs, name: &str) -> Result<Point, String> {
    let docs = &app.document_state;
    docs.grid_point(&app.call_context(()), sheet, &args.operands.values, name)
}
