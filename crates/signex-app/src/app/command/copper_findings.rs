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
use signex_types::check::{CheckReport, Finding};
use signex_types::pcb::PcbBoard;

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

/// The check of `board` as the board at `path` is reported.
fn report_of(path: &Path, rules: &DrcRules, board: &PcbBoard) -> Result<CheckReport, String> {
    #[cfg(test)]
    REPORT_RUNS.with(|runs| runs.set(runs.get() + 1));
    let name = path.display().to_string();
    let en_us = signex_i18n::I18n::en_us();
    signex_drc_dsl::hermetic::check_report_in_memory(board, rules, &name, &*en_us)
}

/// The findings of the board `after` (the board at `path` after an edit)
/// that name one of `copper`; with `before`, the board before an edit that
/// moved existing copper, only those it did not have.
pub(super) fn findings_on(
    path: &Path,
    rules: &DrcRules,
    before: Option<&PcbBoard>,
    after: &PcbBoard,
    copper: &BTreeSet<String>,
) -> Result<Vec<Finding>, String> {
    let after = report_of(path, rules, after)?;
    let before = before
        .map(|board| report_of(path, rules, board))
        .transpose()?;
    Ok(signex_drc::edit_findings::added_on(
        before.as_ref(),
        &after,
        copper,
    ))
}

/// The board a command's DRC checks: `board`, the board after it, or for a
/// dry run its `preview`, the board it would leave (or why not).
pub(super) fn checked_board<'a>(
    board: &'a PcbBoard,
    preview: Option<&'a Result<PcbBoard, String>>,
) -> Result<&'a PcbBoard, String> {
    match preview {
        Some(preview) => preview.as_ref().map_err(String::clone),
        None => Ok(board),
    }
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

    fn run(self) -> Result<Vec<Finding>, String> {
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
    pub(crate) found: Arc<Result<Vec<Finding>, String>>,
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
                .map_err(|error| format!("the check did not finish: {error}"))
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
    check: Result<CopperCheck, String>,
) -> Ran {
    match check {
        Ok(check) => start_check(app, edit, check),
        Err(why) => {
            answer_drc(&mut edit.answer, Err(why));
            (CommandOutcome::Answered(edit.answer), Task::none())
        }
    }
}

/// `answer` with what the check that landed `found`, on the board the edit
/// left: a route's `drc` and `drc_summary`, a move's WARN lines.
pub(crate) fn answer_landed_check(
    answer: &mut Value,
    shape: &CheckedAnswer,
    found: &Result<Vec<Finding>, String>,
) {
    match shape {
        CheckedAnswer::Route => answer_drc(answer, found.clone()),
        CheckedAnswer::Drag(dragged) => super::dragged_tracks::warn_of(found, dragged),
    }
}

/// `answer` for a check that landed after its board closed or changed
/// (`why`; docs/DECISIONS.md, 2026-12-20, #4114): `"drc": null` and
/// `drc_reason`, no finding and no WARN line; a route's `drc_summary` says
/// why too. The check is not run again.
pub(crate) fn answer_stale_check(answer: &mut Value, shape: &CheckedAnswer, why: &str) {
    answer["drc"] = Value::Null;
    answer["drc_reason"] = json!(why);
    if matches!(shape, CheckedAnswer::Route) {
        answer["drc_summary"] = json!(format!("DRC of the new copper is not listed: {why}"));
    }
}

/// A route command's answer gains `drc`, the findings its copper made as
/// `check_drc` lists them, and `drc_summary`, one line that says how many
/// (or that there are none). A check that could not run is `"drc": null`
/// with the reason in `drc_summary`.
pub(super) fn answer_drc(answer: &mut Value, found: Result<Vec<Finding>, String>) {
    match found {
        Ok(findings) => {
            answer["drc_summary"] = json!(summary(findings.len()));
            answer["drc"] = json!(findings);
        }
        Err(why) => {
            answer["drc"] = Value::Null;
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
