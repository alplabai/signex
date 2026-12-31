//! Fix DRC findings on a named board (#2940): `fix_drc_violation` one
//! finding by its waiver key, `fix_drc` every finding of one rule kind. The
//! fixes are `signex_engine::pcb::drc_fix`, worked out off the UI thread on
//! a copy of the board with the rules of the project the target was named
//! through (`board_design_rules_in`) and the parts' 3D bodies
//! (`pcb_drc_bodies`), as `check_drc` checks them. They
//! land as one undo step built on the revision they were worked out from,
//! so a board edited meanwhile refuses them. The answer's shape:
//! `docs/CLI.md`, "Fixing DRC findings".

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::app::engine_ids::app_ids;
use iced::Task;
use serde_json::{Value, json};
use signex_drc::{BodyModels, DrcReport, DrcRules, Violation, WaiverState};
use signex_engine::pcb::drc_fix::{FixRun, FixScope, Fixed, Left, fix_findings};
use signex_i18n::{RenderTranslatable, Translatable, ids, t};
use signex_types::pcb::PcbBoard;
use signex_types::pcb_origin::BoardOrigin;

use crate::app::agent::WaitingCommand;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::state::pcb_edit::CheckedStep;
use crate::app::{Message, PcbMsg, Signex};
use crate::keymap::AppCommandId;

/// A fix run worked out off the UI thread, waiting to land.
#[derive(Debug, Clone)]
pub struct DrcFixComputed {
    pub(crate) waiting: WaitingCommand,
    pub(crate) board: PathBuf,
    /// The board revision the fixes were worked out from.
    pub(crate) expected_revision: u64,
    pub(crate) dry_run: bool,
    pub(crate) result: Result<Arc<WorkedFixes>, String>,
}

/// The fixes worked out, with what the check behind them could not judge
/// as Run DRC would say it (#2986).
#[derive(Debug, Clone)]
pub struct WorkedFixes {
    pub(crate) run: FixRun,
    /// What `check_drc` lists of the check behind the fixes, in its order:
    /// its leading warnings (`pcb_drc_check::drc_leading_warnings`), then the run's
    /// notes but the remarks (`run_notes_by_level`), in Run DRC's words.
    pub(crate) rule_warnings: Vec<String>,
    /// The 3D models that could not be read: those parts were judged on
    /// their stored height.
    pub(crate) unread_models: Vec<String>,
    /// Whether the check behind the fixes checked everything, as
    /// `check_drc` judges it: no leading warning and
    /// `findings::run_is_complete` (a rule gap, a clearance from the
    /// default or an item not checked makes it partial; #3044, #4313).
    pub(crate) rules_applied: bool,
}

impl PartialEq for DrcFixComputed {
    fn eq(&self, other: &Self) -> bool {
        let same_result = match (&self.result, &other.result) {
            (Ok(a), Ok(b)) => Arc::ptr_eq(a, b),
            (Err(a), Err(b)) => a == b,
            _ => false,
        };
        self.waiting == other.waiting
            && self.board == other.board
            && self.expected_revision == other.expected_revision
            && self.dry_run == other.dry_run
            && same_result
    }
}

/// A fix run's refusal, the reason under the catalog's line.
pub(crate) fn fix_refused(why: impl Into<String>) -> CommandOutcome {
    let reason = Translatable::new(ids::DRC_FIX_REFUSED).arg("why", why.into());
    CommandOutcome::Disabled { reason }
}

/// The fixes of `scope` on `board`, with the models of its parts read
/// first when a rule measures a body, and what Run DRC would say beside
/// them: `leading` (`pcb_drc_check::drc_leading_warnings`), the run's notes and
/// the models it could not read (#2986). Blocking IO and many DRC passes:
/// a worker's job.
fn fixes_off_thread(
    board: &PcbBoard,
    rules: &DrcRules,
    libraries: &super::pcb_drc_bodies::DrcLibraries,
    scope: &FixScope,
    leading: Vec<String>,
) -> Result<WorkedFixes, String> {
    let (models, unread_models) = if rules.measures_bodies() {
        super::pcb_drc_bodies::body_models(board, libraries)
    } else {
        (BodyModels::new(), Vec::new())
    };
    let run =
        fix_findings(board, rules, &models, scope, &mut app_ids()).map_err(|e| e.to_string())?;
    use signex_drc::findings::{NoteLevel, run_is_complete, run_notes_by_level};
    // An agent's answer: en-US, as `check_drc` says it: its leading
    // warnings, then the run's notes but the remarks.
    let notes = run_notes_by_level(&run.report);
    let said = (notes.iter())
        .filter(|(level, _)| *level != NoteLevel::Remark)
        .map(|(_, note)| note.render_en_us());
    let rules_applied = leading.is_empty() && run_is_complete(&run.report);
    let rule_warnings = leading.into_iter().chain(said).collect();
    let unread_models = unread_models
        .iter()
        .map(RenderTranslatable::render_en_us)
        .collect();
    Ok(WorkedFixes {
        run,
        rule_warnings,
        unread_models,
        rules_applied,
    })
}

impl Signex {
    /// Start working out the fixes `scope` names on the open board `board`
    /// off the UI thread; the run is answered when they land. With
    /// `dry_run`, the answer says what would change and nothing lands. A fix
    /// that touches a locked item or makes a new finding is not made; no
    /// finding is waived.
    pub(crate) fn start_fix_drc(
        &mut self,
        id: &str,
        args: &CommandArgs,
        target: FixTarget,
        scope: FixScope,
        dry_run: bool,
    ) -> Result<(CommandOutcome, Task<Message>), String> {
        start_fix_drc(self, id, args, target, scope, dry_run)
    }

    /// The fixes a waiting run worked out landed: make them as one undo step
    /// on the revision they were worked out from, and answer.
    pub(crate) fn handle_drc_fix_computed(&mut self, done: DrcFixComputed) -> Task<Message> {
        handle_drc_fix_computed(self, done)
    }

    fn land_drc_fixes(
        &mut self,
        board: &Path,
        expected_revision: u64,
        dry_run: bool,
        result: Result<Arc<WorkedFixes>, String>,
    ) -> Result<Value, String> {
        land_drc_fixes(self, board, expected_revision, dry_run, result)
    }
}

/// The board a fix run works on and the project its target was named
/// through (`None`: the board's own, as a check with no project named).
pub(crate) struct FixTarget {
    pub board: PathBuf,
    pub project: Option<PathBuf>,
}

fn start_fix_drc(
    app: &mut Signex,
    id: &str,
    args: &CommandArgs,
    FixTarget { board, project }: FixTarget,
    scope: FixScope,
    dry_run: bool,
) -> Result<(CommandOutcome, Task<Message>), String> {
    let not_open = || format!("{} is not open", board.display());
    let pcb = app
        .document_state
        .pcb_board(&board)
        .cloned()
        .ok_or_else(not_open)?;
    // The project `check_drc` checks this target in (#4332): the one the
    // target was named through, else the board's own.
    let project = app.document_state.board_project(&board, project.as_deref());
    let rules = super::pcb_drc::board_design_rules_in(app, project, &pcb)?;
    let expected_revision = app
        .document_state
        .board_engine(&board)
        .ok_or_else(not_open)?
        .revision();
    let command = AppCommandId::new(id).map_err(|e| e.to_string())?;
    let project_dir = project.map(|p| p.dir().to_path_buf());
    // What `check_drc` says before the run's notes, so the two agree.
    let leading =
        super::pcb_drc_check::drc_leading_warnings(app, project, &mut serde_json::Map::new());
    let libraries = app
        .drc_library_roots(args, project_dir.as_deref(), &board)
        .map_err(|reason| reason.render_en_us())?;
    let waiting = app.wait_for_command(&command, args);
    let ticket = waiting.ticket;
    let task = Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                fixes_off_thread(&pcb, &rules, &libraries, &scope, leading)
            })
            .await
            .map_err(|e| format!("the fixes did not finish: {e}"))
            .and_then(|run| run)
        },
        move |result| {
            Message::Pcb(PcbMsg::DrcFixComputed(Box::new(DrcFixComputed {
                waiting: waiting.clone(),
                board: board.clone(),
                expected_revision,
                dry_run,
                result: result.map(Arc::new),
            })))
        },
    );
    Ok((CommandOutcome::Deferred { ticket }, task))
}

fn handle_drc_fix_computed(app: &mut Signex, done: DrcFixComputed) -> Task<Message> {
    let DrcFixComputed {
        waiting,
        board,
        expected_revision,
        dry_run,
        result,
    } = done;
    let target = board.clone();
    app.finish_waiting_command(waiting, &target, move |app| {
        match app.land_drc_fixes(&board, expected_revision, dry_run, result) {
            Ok(answer) => CommandOutcome::Answered(answer),
            Err(why) => fix_refused(why),
        }
    })
}

fn land_drc_fixes(
    app: &mut Signex,
    board: &Path,
    expected_revision: u64,
    dry_run: bool,
    result: Result<Arc<WorkedFixes>, String>,
) -> Result<Value, String> {
    let worked = Arc::unwrap_or_clone(result?);
    let changes = !dry_run && !worked.run.commands.is_empty();
    let answer = fix_answer(board, &worked, dry_run, changes);
    if !changes {
        return Ok(answer);
    }
    let label = t!(app.ui_state.i18n, ids::DRC_FIX_UNDO).into_string();
    let step = CheckedStep {
        label: &label,
        expected_revision,
    };
    app.execute_board_commands(board, worked.run.commands, Some(step))
        .map_err(|e| e.to_string())?;
    app.refresh_panel_ctx();
    Ok(answer)
}

/// The answer to a fix run: what it fixed and left, the check of the board
/// the fixes leave (bodies included), and what that check could not judge
/// as Run DRC says it (#2986). A part whose model could not be read was
/// judged on its stored height, and a rule not applied was not checked
/// (#3044), so the remaining count is not given as if the check were
/// whole: `count` is null and `complete` false.
pub(super) fn fix_answer(
    board: &Path,
    worked: &WorkedFixes,
    dry_run: bool,
    changes: bool,
) -> Value {
    let run = &worked.run;
    let mut answer = run_json(board, run, dry_run, changes);
    answer["remaining"] = remaining_json(&run.report, &run.board);
    let complete = worked.unread_models.is_empty() && worked.rules_applied;
    answer["remaining"]["complete"] = json!(complete);
    if !complete {
        answer["remaining"]["count"] = Value::Null;
    }
    let warnings: Vec<&String> = (worked.rule_warnings.iter())
        .chain(&worked.unread_models)
        .collect();
    answer["warnings"] = json!(warnings);
    answer
}

/// What a run fixed and left, before the check after it.
fn run_json(board: &Path, run: &FixRun, dry_run: bool, changed: bool) -> Value {
    let origin = run.board.options.origin;
    json!({
        "board": board.display().to_string(),
        "dry_run": dry_run,
        "changed": changed,
        "fixed": run.fixed.iter().map(|f| fixed_json(f, origin)).collect::<Vec<_>>(),
        "left": run.left.iter().map(|l| left_json(l, origin)).collect::<Vec<_>>(),
    })
}

/// A finding as the answer names it: its waiver key, rule, words, items
/// and place, `at_mm` in the edit frame from `origin`.
fn finding_json(key: &str, v: &Violation, origin: BoardOrigin) -> Value {
    json!({
        "id": key,
        "rule": signex_drc::rule_id(v),
        "kind": v.kind.rule_id(),
        "message": signex_drc::findings::describe(v),
        "items": v.items.iter().map(signex_drc::findings::item_id).collect::<Vec<_>>(),
        "at_mm": signex_drc::findings::edit_frame_mm(v.at, origin),
    })
}

fn fixed_json(fixed: &Fixed, origin: BoardOrigin) -> Value {
    let mut out = finding_json(&fixed.key, &fixed.violation, origin);
    out["changed"] = json!(fixed.changed);
    out["cleared_by"] = json!(fixed.cleared_by);
    out
}

fn left_json(left: &Left, origin: BoardOrigin) -> Value {
    let mut out = finding_json(&left.key, &left.violation, origin);
    out["reason"] = json!(left.reason.code());
    out["why"] = json!(left.reason.message());
    out
}

/// The open findings of `report` on `board`, a rule switched on and not
/// waived, and how many are waived.
fn remaining_json(report: &DrcReport, board: &PcbBoard) -> Value {
    let shown = report
        .violations
        .iter()
        .filter(|v| report.severity_of(v).is_some());
    let (mut open, mut waived) = (Vec::new(), 0);
    for v in shown {
        match signex_drc::waiver_state(&board.options.drc_waivers, v, board) {
            WaiverState::Waived(_) => waived += 1,
            WaiverState::Lapsed(_) | WaiverState::Open => {
                let key = signex_drc::waiver_key(v);
                open.push(finding_json(&key, v, board.options.origin));
            }
        }
    }
    json!({"count": open.len(), "waived": waived, "findings": open})
}

#[cfg(test)]
#[path = "pcb_drc_fix_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "pcb_drc_fix_project_tests.rs"]
mod project_tests;

#[cfg(test)]
#[path = "board_project_rule_tests.rs"]
mod board_project_rule_tests;
