//! What an edit's own copper broke (docs/DECISIONS.md, 2026-12-20): DRC of
//! the board after the edit, in the shape `check_drc` reports
//! (`hermetic::check_report_after`), and the findings that name the
//! items the edit added or moved (`signex_drc::edit_findings`). The board
//! before the edit is checked too only when the edit moved copper the board
//! already had, so the findings that copper had before are not listed. That
//! check is not run again when an earlier answer checked the same board
//! with the same rules (`core::checks::edit_checks`, #4139).
//! Every route command lists them in its answer; `set_footprint_position`
//! warns of the shorts of the copper it dragged. The rules are the ones Run
//! DRC uses, compiled once; no library is read, so a part's 3D body is its
//! stored height. See `docs/CLI.md`, "Routing a board".
//!
//! The check is a full DRC run, so it runs off the UI thread (#4114,
//! ADR-0006 "What is not an effect"): the edit lands at once and its
//! command answers when the check lands (`agent::owed_copper`).

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use iced::Task;
use serde_json::{Value, json};
use signex_drc::edit_findings::EditFindings;
use signex_drc::{Drawn, DrcRules, Known};
use signex_drc_dsl::hermetic::{CheckedReport, check_report_after};
use signex_types::check::CheckReport;
use signex_types::pcb::PcbBoard;

use super::core_route::run_board;
use super::drc_coverage;
use super::operand_handlers::refused;
use super::{CommandArgs, CommandOutcome, Ran};
use crate::app::agent::{AgentMsg, CheckedEdit};
use crate::app::core::checks::edit_checks::CheckedBoard;
use crate::app::state::DrawnBoard;
use crate::app::state::commands::board_route::operands::tool_refusal;
pub(super) use crate::app::state::commands::board_then_check::checked_board;
pub(crate) use crate::app::state::commands::board_then_check::{CheckFailure, CheckedAnswer};
use crate::app::state::commands::board_then_check::{CheckStart, CopperCheck};
use crate::app::state::commands::{BoardThenCheckPlan, PlanRefusal};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

#[cfg(test)]
thread_local! {
    static REPORT_RUNS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many checks this thread has run for an answer (tests only): the
/// thread that runs `update` runs none (#4114).
#[cfg(test)]
pub(super) fn report_runs() -> usize {
    REPORT_RUNS.with(std::cell::Cell::get)
}

/// What a landed check says: what it found and covered, or why it did
/// not run.
pub(crate) type CheckResult = Result<EditFindings, CheckFailure>;

/// The check of `board` as the board at `path` is reported, started from
/// the check `earlier` where that is sound and from `drawn`, the fills and
/// ratsnest of the same board.
fn report_of(
    path: &Path,
    rules: &DrcRules,
    board: &PcbBoard,
    earlier: Option<&CheckedBoard>,
    drawn: Option<Drawn<'_>>,
) -> Result<CheckedReport, CheckFailure> {
    #[cfg(test)]
    REPORT_RUNS.with(|runs| runs.set(runs.get() + 1));
    let name = path.display().to_string();
    let en_us = signex_i18n::I18n::en_us();
    let workers = crate::io_ports::cores::checks();
    let known = Known {
        earlier: earlier.and_then(CheckedBoard::as_earlier),
        drawn,
    };
    check_report_after(known, board, rules, &name, &*en_us, workers)
        .map_err(|why| CheckFailure::new(CheckFailure::CHECK_FAILED, why))
}

/// The check of `board`: the one of `earlier` made from the same board and
/// rules (#4139), or a new one, started from the first of `earlier`.
fn checked(
    path: &Path,
    rules: &DrcRules,
    board: PcbBoard,
    earlier: &[Arc<CheckedBoard>],
    drawn: &[DrawnBoard],
) -> Result<Arc<CheckedBoard>, CheckFailure> {
    if let Some(same) = (earlier.iter()).find(|check| check.is_of(path, rules, &board)) {
        return Ok(Arc::clone(same));
    }
    let start = earlier.first().map(Arc::as_ref);
    let drawn = drawn.iter().find_map(|drawn| drawn.of(&board));
    let report = report_of(path, rules, &board, start, drawn)?;
    let check = CheckedBoard::new(path, rules, board, report);
    #[cfg(test)]
    let check = check.made_from_view(drawn.is_some());
    Ok(Arc::new(check))
}

/// What [`CheckJob::run`] finds with no earlier check to reuse.
#[cfg(test)]
pub(super) fn findings_on(
    path: &Path,
    rules: &DrcRules,
    before: Option<&PcbBoard>,
    after: &PcbBoard,
    copper: &BTreeSet<String>,
) -> CheckResult {
    let check = CopperCheck {
        path: path.to_path_buf(),
        rules: rules.clone(),
        before: before.cloned(),
        after: after.clone(),
        copper: copper.clone(),
        dry_run: false,
    };
    CheckJob::of(check).run().found
}

/// The findings on `copper` of the check `after`, with the check `before`
/// when one ran; a `before` that failed keeps the after pass's findings as
/// partial ones whose novelty is uncertain (#4141), never losing them.
pub(super) fn edit_findings_of(
    after: &CheckReport,
    before: Option<Result<&CheckReport, CheckFailure>>,
    copper: &BTreeSet<String>,
) -> EditFindings {
    use signex_drc::edit_findings::{edit_check, edit_check_before_failed};
    match before {
        None => edit_check(None, after, copper),
        Some(Ok(before)) => edit_check(Some(before), after, copper),
        Some(Err(failure)) => {
            let failed = signex_types::check::CoverageGap {
                code: failure.code.to_string(),
                message: failure.why,
            };
            edit_check_before_failed(after, copper, failed)
        }
    }
}

/// The design rules of the board at `path`, or why they did not compile.
pub(super) fn board_rules(
    app: &Signex,
    path: &Path,
    board: &PcbBoard,
) -> Result<DrcRules, CheckFailure> {
    (app.board_design_rules(path, board))
        .map(|(rules, _)| rules)
        .map_err(|why| CheckFailure::new(CheckFailure::RULES_NOT_COMPILED, why))
}

/// A check on its worker, and what it can start from.
struct CheckJob {
    check: CopperCheck,
    /// The checks kept of this board when the check started.
    earlier: Vec<Arc<CheckedBoard>>,
    /// The board in view then and the one in view before it, each with its
    /// fills and ratsnest.
    drawn: Vec<DrawnBoard>,
}

/// What a [`CheckJob`] found, and the checks it leaves for the next edit,
/// newest first.
struct Landed {
    found: CheckResult,
    checks: Vec<Arc<CheckedBoard>>,
}

impl Landed {
    fn failed(failure: CheckFailure) -> Self {
        Self {
            found: Err(failure),
            checks: Vec::new(),
        }
    }
}

impl CopperCheck {
    pub(super) fn new(
        path: &Path,
        rules: DrcRules,
        before: Option<PcbBoard>,
        after: &PcbBoard,
        copper: BTreeSet<String>,
    ) -> Self {
        Self {
            path: path.to_path_buf(),
            rules,
            before,
            after: after.clone(),
            copper,
            dry_run: false,
        }
    }

    /// This check, of a dry run's preview when `dry_run`.
    pub(super) fn of_dry_run(self, dry_run: bool) -> Self {
        Self { dry_run, ..self }
    }
}

impl CheckJob {
    /// `check` with nothing to start from.
    fn of(check: CopperCheck) -> Self {
        Self {
            check,
            earlier: Vec::new(),
            drawn: Vec::new(),
        }
    }

    /// The findings of the board after the edit that name its copper; with
    /// a board before an edit that moved existing copper, only those that
    /// board did not have. With what each check did not cover (#4141). The
    /// board before is checked first, so the check of the board after can
    /// start from it (#4139).
    fn run(self) -> Landed {
        let Self {
            check: asked,
            mut earlier,
            drawn,
        } = self;
        let check =
            |board, earlier: &[_]| checked(&asked.path, &asked.rules, board, earlier, &drawn);
        let before = asked.before.map(|board| check(board, &earlier));
        if crate::io_ports::cores::reuse_checks()
            && let Some(Ok(before)) = &before
        {
            earlier.insert(0, Arc::clone(before));
        }
        let after = match check(asked.after, &earlier) {
            Ok(after) => after,
            Err(failure) => return Landed::failed(failure),
        };
        let report_before = (before.as_ref()).map(|before| match before {
            Ok(before) => Ok(before.report()),
            Err(failure) => Err(failure.clone()),
        });
        let found = Ok(edit_findings_of(
            after.report(),
            report_before,
            &asked.copper,
        ));
        let after = (!asked.dry_run).then_some(after);
        Landed {
            found,
            checks: (after.into_iter())
                .chain(before.and_then(Result::ok))
                .collect(),
        }
    }
}

/// A check that landed: the ticket its command waits on, and what it
/// found or why it did not run.
#[derive(Debug, Clone)]
pub struct CopperChecked {
    pub(crate) ticket: u64,
    pub(crate) found: Arc<CheckResult>,
    /// The checks it ran or reused, kept for the next edit (#4139).
    pub(crate) checks: Vec<Arc<CheckedBoard>>,
}

/// The catalog id `id` of the command whose answer waits for a check, or
/// why it is no id; asked before the edit lands.
pub(super) fn checked_command(id: &str) -> Result<AppCommandId, Ran> {
    AppCommandId::new(id).map_err(refused)
}

/// Run `plan` for `command` from `args`: the edit as one undo step, then the
/// check of its copper, when the plan finds one to run. The command waits for
/// it; one that cannot run is said in the answer now.
pub(super) fn run_board_then_check(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
    plan: BoardThenCheckPlan,
) -> Result<Ran, PlanRefusal> {
    let BoardThenCheckPlan { edit, tool, check } = plan;
    let board = edit.board.clone();
    let mut answer = run_board(app, edit).map_err(|refusal| match (tool, refusal) {
        (Some(tool), PlanRefusal::Named(why)) => PlanRefusal::Named(tool_refusal(tool, why)),
        (_, refusal) => refusal,
    })?;
    let start = (app.document_state).copper_check(&board, *check, &mut answer);
    Ok(match start {
        CheckStart::Nothing => (CommandOutcome::Answered(answer), Task::none()),
        CheckStart::Run(check, shape) => {
            let edit = CheckedEdit {
                command,
                args,
                board: &board,
                answer,
                shape,
            };
            start_check(app, edit, *check)
        }
        CheckStart::CannotRun(failure, shape) => {
            answer_landed_check(&mut answer, &shape, &Err(failure));
            (CommandOutcome::Answered(answer), Task::none())
        }
    })
}

/// Start `check` off the UI thread for `edit`, which landed: its command
/// waits on the ticket and is answered when the check lands.
fn start_check(app: &mut Signex, edit: CheckedEdit<'_>, check: CopperCheck) -> Ran {
    let job = if crate::io_ports::cores::reuse_checks() {
        let view = &app.interaction_state.pcb_ratsnest;
        CheckJob {
            earlier: app.document_state.edit_checks.of(&check.path),
            drawn: (view.drawn().into_iter())
                .chain(view.drawn_before())
                .collect(),
            check,
        }
    } else {
        CheckJob::of(check)
    };
    let ticket = app.owe_copper_check(edit);
    let task = check_task(ticket, move || job.run());
    (CommandOutcome::Deferred { ticket }, task)
}

/// `run` off the UI thread, landing for `ticket`. One that panics lands as a
/// failed check, so the answer still comes and says why.
fn check_task(ticket: u64, run: impl FnOnce() -> Landed + Send + 'static) -> Task<Message> {
    Task::perform(crate::io_ports::worker::run_pure(run), move |landed| {
        let landed = landed.unwrap_or_else(|error| {
            let why = format!("the check did not finish: {error}");
            Landed::failed(CheckFailure::new(CheckFailure::CHECK_FAILED, why))
        });
        let checked = CopperChecked {
            ticket,
            found: Arc::new(landed.found),
            checks: landed.checks,
        };
        Message::Agent(AgentMsg::CopperChecked(Box::new(checked)))
    })
}

/// The check of `ticket` when a job on one of its workers panics with
/// `reason`.
#[cfg(test)]
pub(super) fn panicking_check(ticket: u64, reason: &'static str) -> Task<Message> {
    check_task(ticket, move || {
        let workers: &dyn signex_drc::Workers = crate::io_ports::cores::checks();
        workers.run(4, &|at| assert!(at != 3, "{reason}"));
        unreachable!("a job panicked")
    })
}

/// A route command's answer once its edit landed: its `check` started, or,
/// for a check that cannot run, the answer now with the reason.
pub(super) fn answer_route(
    app: &mut Signex,
    mut edit: CheckedEdit<'_>,
    check: Result<CopperCheck, CheckFailure>,
) -> Ran {
    match check {
        Ok(check) => start_check(app, edit, check),
        Err(failure) => {
            let found = Err(failure);
            answer_drc(&mut edit.answer, &found);
            drc_coverage::warn_route(&found);
            (CommandOutcome::Answered(edit.answer), Task::none())
        }
    }
}

/// `answer` with what the check that landed `found`, on the board the edit
/// left: `drc_coverage`, a route's `drc` and `drc_summary`, a move's WARN
/// lines, and one WARN line when the check is incomplete or failed (#4141).
/// Called only for a check whose board is as the edit left it, so a stale
/// check says nothing in Messages.
pub(crate) fn answer_landed_check(answer: &mut Value, shape: &CheckedAnswer, found: &CheckResult) {
    match shape {
        CheckedAnswer::Route => {
            answer_drc(answer, found);
            drc_coverage::warn_route(found);
        }
        CheckedAnswer::Drag(dragged) => {
            drc_coverage::answer(answer, found);
            super::dragged_tracks::warn_of(found, dragged);
        }
    }
}

/// `answer` for a check that landed after its board closed or changed
/// (`code`, `why`; docs/DECISIONS.md, 2026-12-20, #4114): `"drc": null`,
/// `drc_reason` and a `stale` `drc_coverage`, no finding and no WARN line;
/// a route's `drc_summary` says why too. The check is not run again.
pub(crate) fn answer_stale_check(answer: &mut Value, shape: &CheckedAnswer, code: &str, why: &str) {
    answer["drc"] = Value::Null;
    answer["drc_reason"] = json!(why);
    answer["drc_coverage"] = drc_coverage::stale(code, why);
    if matches!(shape, CheckedAnswer::Route) {
        answer["drc_summary"] = json!(format!("DRC of the new copper is not listed: {why}"));
    }
}

/// A route command's answer gains `drc`, the findings its copper made as
/// `check_drc` lists them, `drc_summary`, one line that says how many (or
/// that there are none), and `drc_coverage` (#4141). A check that did not
/// cover the whole board is `"drc": null`, its findings so far under
/// `drc_coverage.partial_findings`; one that could not run is `"drc": null`
/// with the reason in `drc_summary`.
pub(super) fn answer_drc(answer: &mut Value, found: &CheckResult) {
    drc_coverage::answer(answer, found);
    match found {
        Ok(checked) => match checked.complete() {
            Some(findings) => {
                answer["drc_summary"] = json!(summary(findings.len()));
                answer["drc"] = json!(findings);
            }
            None => {
                let partial = checked.partial().len();
                let said = drc_coverage::incomplete_summary(checked.coverage(), partial);
                answer["drc_summary"] = json!(said);
                answer["drc"] = Value::Null;
            }
        },
        Err(failure) => {
            answer["drc"] = Value::Null;
            let why = &failure.why;
            answer["drc_summary"] = json!(format!("DRC was not run on the new copper: {why}"));
        }
    }
}

fn summary(count: usize) -> String {
    match count {
        0 => "DRC: no new finding on the new copper".to_string(),
        1 => "DRC: 1 new finding on the new copper, listed in `drc`".to_string(),
        n => format!("DRC: {n} new findings on the new copper, listed in `drc`"),
    }
}
