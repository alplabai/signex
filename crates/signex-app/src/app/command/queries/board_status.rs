//! `board_status document=<board>` (#2460): the numbers the board's status
//! bar shows, read from the same state (the connection counts cached with
//! the ratsnest for the board's revision, the last DRC run), with the parts
//! not placed yet, the waived DRC findings, the routed length and the board
//! against its schematic. The last is the report `check_board_against_schematic`
//! answers, so both agree; it is read off the UI thread, and the answer
//! comes when it lands. A board in no project answers at once with
//! `"schematic": null`. Shape: `docs/CLI.md`, "Board status".

use std::path::Path;

use iced::Task;
use serde_json::{Value, json};
use signex_types::pcb::PcbBoard;

use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::compare_board::JobMode;
use crate::app::document::DocumentKey;
use crate::app::project_sheets::project_root_sheet_path;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

impl Signex {
    /// Answer the counters of the board `args` names; with a schematic to
    /// compare, once the comparison lands.
    pub(super) fn board_status_query(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
    ) -> (CommandOutcome, Task<Message>) {
        board_status_query(self, command, args)
    }

    /// The loaded board `args` names and its counters, the board against
    /// the schematic left for the comparison.
    fn board_status_now(&self, args: &CommandArgs) -> Result<(std::path::PathBuf, Value), String> {
        board_status_now(self, args)
    }

    fn board_status_json(&self, path: &Path, board: &PcbBoard) -> Value {
        board_status_json(self, path, board)
    }
}

fn board_status_query(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
) -> (CommandOutcome, Task<Message>) {
    let (path, status) = match app.board_status_now(args) {
        Ok(found) => found,
        Err(why) => {
            let reason =
                signex_i18n::Translatable::new(signex_i18n::ids::BOARD_STATUS_COMMAND_REFUSED)
                    .arg("why", why);
            return (CommandOutcome::Disabled { reason }, Task::none());
        }
    };
    let project = app
        .document_state
        .board_project(&path, None)
        .filter(|project| project_root_sheet_path(project).is_some())
        .map(|project| project.id);
    let Some(project) = project else {
        let mut status = status;
        status["schematic"] = Value::Null;
        return (CommandOutcome::Answered(status), Task::none());
    };
    app.start_compare_job(command, args, (project, path), JobMode::Status(status))
}

fn board_status_now(
    app: &Signex,
    args: &CommandArgs,
) -> Result<(std::path::PathBuf, Value), String> {
    let Some(OperandValue::Document(target)) = args.operand("document") else {
        return Err("`board_status` needs the operand `document`".into());
    };
    let entry = app.resolve_document_target(target)?;
    let Some(DocumentKey::Pcb(path)) = &entry.key else {
        return Err(format!("{} is not an open board", entry.name));
    };
    let board = app
        .document_state
        .pcb_board(path)
        .ok_or_else(|| format!("{} is not loaded", entry.name))?;
    Ok((path.clone(), app.board_status_json(path, board)))
}

/// The connection counts of `board` at `path`: the status bar's, when they
/// were computed for the board's revision; else the board job's work run
/// now. `query_unrouted_connections` reads the same kept counts and waits
/// for the job instead.
fn connection_counts_of(app: &Signex, path: &Path, board: &PcbBoard) -> pcb_geom::ConnectionCounts {
    let revision = app.board_revision(path);
    // Counts of other edge gaps (a rule edited since) are worked out again.
    let gaps = app.board_pour_edge_gaps(path, board);
    match app
        .interaction_state
        .pcb_ratsnest
        .counts_keeping(path, revision, &gaps)
    {
        Some(counts) => counts.clone(),
        None => {
            let one = pcb_geom::OneWorker;
            pcb_geom::fills_and_rats_keeping_edges_on(board, None, &gaps, &one).counts
        }
    }
}

fn board_status_json(app: &Signex, path: &Path, board: &PcbBoard) -> Value {
    let revision = app.board_revision(path);
    let counts = connection_counts_of(app, path, board);
    let off_board = pcb_geom::off_board_footprints(board).map(|ids| {
        let ids: Vec<String> = ids.iter().map(ToString::to_string).collect();
        json!({ "count": ids.len(), "ids": ids })
    });
    let drc = match app.drc_run_for(path) {
        None => {
            json!({
                "ran": false,
                "violations": 0,
                "waived": 0,
                "edits_since": Value::Null,
                "finished_at": Value::Null,
            })
        }
        Some(run) => {
            let done = run.done;
            // The findings whose rule is on, and those of them the
            // board's waivers cover, both read from the report itself:
            // the DRC panel lists at most its first rows (#2986), and
            // both counts come from the one set (#3044).
            let report = &done.report;
            let waivers = &board.options.drc_waivers;
            let shown: Vec<_> = (report.violations.iter())
                .filter(|v| report.severity_of(v).is_some())
                .collect();
            let waived = (shown.iter())
                .filter(|v| {
                    matches!(
                        signex_drc::waiver_state(waivers, v, board),
                        signex_drc::WaiverState::Waived(_)
                    )
                })
                .count();
            json!({
                "ran": true,
                "violations": shown.len(),
                "waived": waived,
                "edits_since": run.edits_since,
                "stale": run.stale,
                // Which run this is, Run DRC's or `check_drc`'s (#4093).
                "finished_at": chrono::DateTime::<chrono::Utc>::from(done.finished_at)
                    .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            })
        }
    };
    json!({
        "board": path.display().to_string(),
        "revision": revision,
        "parts": { "total": board.footprints.len(), "off_board": off_board },
        "connections": {
            "total": counts.total,
            "routed": counts.routed(),
            "unrouted": counts.unrouted,
        },
        "unrouted_nets": counts.per_net.len(),
        "drc": drc,
        "routed_length_mm": pcb_geom::total_routed_length_mm(board),
    })
}
