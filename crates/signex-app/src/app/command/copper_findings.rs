//! What an edit's own copper broke (docs/DECISIONS.md, 2026-12-20): DRC of
//! the board after the edit, in the shape `check_drc` reports
//! (`hermetic::check_report_in_memory`), and the findings that name the
//! items the edit added or moved (`signex_drc::edit_findings`). The board
//! before the edit is checked too only when the edit moved copper the board
//! already had, so the findings that copper had before are not listed.
//! Every route command lists them in its answer; `set_footprint_position`
//! warns of the shorts of the copper it dragged. The rules are the ones Run
//! DRC uses, compiled once; no library is read, so a part's 3D body is its
//! stored height. See `docs/CLI.md`, "Routing a board".
//!
//! The check is a full DRC run, so it runs off the UI thread (#4114,
//! ADR-0006 "What is not an effect"): the edit lands at once and its
//! command answers when the check lands (`agent::owed_copper`).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use serde_json::{Value, json};
use signex_drc::DrcRules;
use signex_drc::edit_findings::EditFindings;
use signex_types::check::CheckReport;
use signex_types::pcb::PcbBoard;

use super::drc_coverage;
use super::operand_handlers::refused;
use super::{CommandOutcome, Ran};
use crate::app::agent::{AgentMsg, CheckedEdit};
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

/// Why an edit's check did not run (#4141): `code`, what a client reads in
/// `drc_coverage`, and the reason in words. Never a failed edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CheckFailure {
    pub(crate) code: &'static str,
    pub(crate) why: String,
}

impl CheckFailure {
    /// A dry run's commands would not apply, so it has no board to check.
    pub(crate) const PREVIEW_NOT_APPLIED: &'static str = "preview_not_applied";
    /// The board's design rules did not compile.
    pub(crate) const RULES_NOT_COMPILED: &'static str = "rules_not_compiled";
    /// The check ran and failed, or its worker did not finish.
    pub(crate) const CHECK_FAILED: &'static str = "check_failed";

    pub(crate) fn new(code: &'static str, why: impl Into<String>) -> Self {
        Self {
            code,
            why: why.into(),
        }
    }
}

/// What a landed check says: what it found and covered, or why it did
/// not run.
pub(crate) type CheckResult = Result<EditFindings, CheckFailure>;

/// The check of `board` as the board at `path` is reported.
fn report_of(path: &Path, rules: &DrcRules, board: &PcbBoard) -> Result<CheckReport, CheckFailure> {
    #[cfg(test)]
    REPORT_RUNS.with(|runs| runs.set(runs.get() + 1));
    let name = path.display().to_string();
    let en_us = signex_i18n::I18n::en_us();
    let workers = crate::io_ports::cores::checks();
    signex_drc_dsl::hermetic::check_report_in_memory(board, rules, &name, &*en_us, workers)
        .map_err(|why| CheckFailure::new(CheckFailure::CHECK_FAILED, why))
}

/// The findings of the board `after` (the board at `path` after an edit)
/// that name one of `copper`; with `before`, the board before an edit that
/// moved existing copper, only those it did not have. With what each check
/// did not cover (#4141).
pub(super) fn findings_on(
    path: &Path,
    rules: &DrcRules,
    before: Option<&PcbBoard>,
    after: &PcbBoard,
    copper: &BTreeSet<String>,
) -> CheckResult {
    let after = report_of(path, rules, after)?;
    let before = before.map(|board| report_of(path, rules, board));
    Ok(edit_findings_of(&after, before, copper))
}

/// The findings on `copper` of the check `after`, with the check `before`
/// when one ran; a `before` that failed keeps the after pass's findings as
/// partial ones whose novelty is uncertain (#4141), never losing them.
pub(super) fn edit_findings_of(
    after: &CheckReport,
    before: Option<Result<CheckReport, CheckFailure>>,
    copper: &BTreeSet<String>,
) -> EditFindings {
    use signex_drc::edit_findings::{edit_check, edit_check_before_failed};
    match before {
        None => edit_check(None, after, copper),
        Some(Ok(before)) => edit_check(Some(&before), after, copper),
        Some(Err(failure)) => {
            let failed = signex_types::check::CoverageGap {
                code: failure.code.to_string(),
                message: failure.why,
            };
            edit_check_before_failed(after, copper, failed)
        }
    }
}

/// The board a command's DRC checks: `board`, the board after it, or for a
/// dry run its `preview`, the board it would leave (or why not).
pub(super) fn checked_board<'a>(
    board: &'a PcbBoard,
    preview: Option<&'a Result<PcbBoard, String>>,
) -> Result<&'a PcbBoard, CheckFailure> {
    match preview {
        Some(preview) => (preview.as_ref())
            .map_err(|why| CheckFailure::new(CheckFailure::PREVIEW_NOT_APPLIED, why.clone())),
        None => Ok(board),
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

/// What an answer's check reads, owned, for the worker: the board at
/// `path` after the edit, the board before it when the edit moved copper the
/// board had, the compiled rules and the ids of the edit's copper.
pub(crate) struct CopperCheck {
    path: PathBuf,
    rules: DrcRules,
    before: Option<PcbBoard>,
    after: PcbBoard,
    copper: BTreeSet<String>,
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
        }
    }

    fn run(self) -> CheckResult {
        let before = self.before.as_ref();
        findings_on(&self.path, &self.rules, before, &self.after, &self.copper)
    }
}

/// What a landed check adds to the answer that waited for it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum CheckedAnswer {
    /// A route or a via: `drc` and `drc_summary`.
    Route,
    /// A footprint move: a WARN line per new short on the copper it dragged,
    /// these ids.
    Drag(BTreeSet<String>),
}

/// A check that landed: the ticket its command waits on, and what it
/// found or why it did not run.
#[derive(Debug, Clone)]
pub struct CopperChecked {
    pub(crate) ticket: u64,
    pub(crate) found: Arc<CheckResult>,
}

/// The catalog id `id` of the command whose answer waits for a check, or
/// why it is no id; asked before the edit lands.
pub(super) fn checked_command(id: &str) -> Result<AppCommandId, Ran> {
    AppCommandId::new(id).map_err(refused)
}

/// Start `check` off the UI thread for `edit`, which landed: its command
/// waits on the ticket and is answered when the check lands.
pub(super) fn start_check(app: &mut Signex, edit: CheckedEdit<'_>, check: CopperCheck) -> Ran {
    let ticket = app.owe_copper_check(edit);
    let task = Task::perform(
        crate::io_ports::worker::run_pure(move || check.run()),
        move |found| {
            let found = found
                .map_err(|error| {
                    let why = format!("the check did not finish: {error}");
                    CheckFailure::new(CheckFailure::CHECK_FAILED, why)
                })
                .and_then(|found| found);
            let checked = CopperChecked {
                ticket,
                found: Arc::new(found),
            };
            Message::Agent(AgentMsg::CopperChecked(Box::new(checked)))
        },
    );
    (CommandOutcome::Deferred { ticket }, task)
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
