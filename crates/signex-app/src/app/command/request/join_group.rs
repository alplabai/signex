//! `join_group=N` (#4166): a command client's board edit joins the undo
//! group N an earlier board command of the same client answered, so a job
//! done in several commands is one step for Undo, Redo and `revert`.
//!
//! The join is checked before the command runs and refused, with nothing
//! changed, unless N is a step this client made, held by the named board
//! alone, the newest step there with nothing to redo. No group is ever
//! open between commands: each join adds finished steps to a finished
//! group. An accepted join holds the board's undo depth while the run goes,
//! and once it landed its steps fold into N's newest step, so the group
//! costs one step of the depth (`request/undo_group.rs`); a joined run that
//! did not land takes back the board steps it recorded. The rules are in
//! `docs/AGENT_EDITS.md`,
//! "Joining an undo group".

use std::path::{Path, PathBuf};

use serde_json::Value;
use signex_commands::catalog::join_codes;
use signex_engine::UndoGroupId;

use super::{RefusalCause, RequestOutcome};
use crate::app::Signex;
use crate::app::agent::Origin;
use crate::app::command::board_edit_operands::named_board;
use crate::app::command::{CommandArgs, OperandValue};
use crate::app::core::undo_groups::file_names;
use crate::command::catalog::JOIN_GROUP;
use crate::extension::EditKind;

/// Why a join is refused: the name a client matches on (`code` on the reply
/// line) and the reason, or a reason with no name.
enum JoinRefusal {
    Named(&'static str, String),
    Plain(String),
}

impl Signex {
    /// The undo group the request's steps join (`join_group`), checked
    /// before it runs: `Ok(None)` without the operand, and the refusal,
    /// with its code noted, when the join may not be made. `client` is the
    /// command client the request came from; `None` on the window and in a
    /// headless run, which have no client step to join.
    pub(crate) fn join_target(
        &mut self,
        args: &CommandArgs,
        client: Option<&Origin>,
    ) -> Result<Option<UndoGroupId>, RequestOutcome> {
        join_target(self, args, client)
    }

    /// A run joining a group that did not land: take back the plain board
    /// steps it recorded after `mark`, so the group is as it was, and say
    /// which boards it could not take them back on.
    pub(crate) fn roll_back_joined_run(&mut self, mark: signex_engine::StepMark) -> JoinRollBack {
        roll_back_joined_run(self, mark)
    }
}

/// What [`Signex::roll_back_joined_run`] did, each list in path order.
pub(crate) struct JoinRollBack {
    /// The boards it took steps back on: each is at a new revision.
    pub(crate) taken_back: Vec<PathBuf>,
    /// The boards whose steps could not be taken back: they may still hold
    /// the run's change.
    pub(crate) stuck: Vec<PathBuf>,
}

impl JoinRollBack {
    /// What a reason ends with when a board could not be taken back: one
    /// clause per board, `None` when every board went back.
    pub(crate) fn stuck_note(&self) -> Option<String> {
        if self.stuck.is_empty() {
            return None;
        }
        let clauses: Vec<String> = (self.stuck.iter())
            .map(|board| {
                let name = file_names(std::slice::from_ref(board));
                format!(
                    "the board may still hold the command's change on {name}; read the board again"
                )
            })
            .collect();
        Some(clauses.join("; "))
    }
}

/// A dry run's answer whose join would be accepted names the group the run
/// would join as `join_group`; every other outcome is as it was.
pub(crate) fn with_join_answer(
    outcome: RequestOutcome,
    join: Option<UndoGroupId>,
) -> RequestOutcome {
    let Some(join) = join else {
        return outcome;
    };
    match outcome {
        RequestOutcome::Answered {
            data: Value::Object(mut answer),
            undo_group,
        } if answer.get("dry_run") == Some(&Value::Bool(true)) => {
            answer.insert(JOIN_GROUP.name.to_string(), Value::from(join.get()));
            RequestOutcome::Answered {
                data: Value::Object(answer),
                undo_group,
            }
        }
        other => other,
    }
}

fn join_target(
    app: &mut Signex,
    args: &CommandArgs,
    client: Option<&Origin>,
) -> Result<Option<UndoGroupId>, RequestOutcome> {
    let Some(operand) = args.operand(JOIN_GROUP.name) else {
        return Ok(None);
    };
    let refusal = match checked_join(app, args, operand, client) {
        Ok((group, board)) => {
            // Its steps fold once it landed: none may push an older one out.
            app.document_state.hold_join_depth(&board);
            return Ok(Some(group));
        }
        Err(refusal) => refusal,
    };
    let reason = match refusal {
        JoinRefusal::Named(code, reason) => {
            app.document_state.note_refusal_code(code);
            reason
        }
        JoinRefusal::Plain(reason) => reason,
    };
    Err(RequestOutcome::refused(reason, RefusalCause::NotAvailable))
}

fn named(code: &'static str, reason: String) -> JoinRefusal {
    JoinRefusal::Named(code, format!("{reason}; nothing was changed"))
}

/// The group `operand` names and the board `args` names, when this client
/// may join it there.
fn checked_join(
    app: &mut Signex,
    args: &CommandArgs,
    operand: &OperandValue,
    client: Option<&Origin>,
) -> Result<(UndoGroupId, PathBuf), JoinRefusal> {
    let Some(client) = client.filter(|origin| origin.is_agent()) else {
        return Err(named(
            join_codes::JOIN_NEEDS_CLIENT,
            "`join_group` joins the steps of a command client on the command channel".to_string(),
        ));
    };
    let group = match operand {
        OperandValue::Text(text) => text.trim().parse::<u64>().ok().map(UndoGroupId::new),
        _ => None,
    }
    .ok_or_else(|| {
        named(
            join_codes::JOIN_BAD_GROUP,
            "`join_group` must be the whole number a board command answered as `group`".to_string(),
        )
    })?;
    let number = group.get();
    let edits = &app.document_state.agent_edits;
    if !edits.labels.contains_key(&group) {
        return Err(named(
            join_codes::JOIN_UNKNOWN_GROUP,
            format!("group {number} is not a step a command client made in this session"),
        ));
    }
    if edits.origins.get(&group) != Some(client) {
        return Err(named(
            join_codes::JOIN_OTHER_CLIENT,
            format!("group {number} was made by another command client"),
        ));
    }
    let board = named_board(app, args, "`join_group`")
        .map_err(|reason| named(join_codes::JOIN_NOT_A_BOARD, reason))?;
    if let Some(refusal) = board_refusal(app, &board, group) {
        return Err(refusal);
    }
    // The run is an edit of the board: its lease is asked first.
    if let Some(reason) = app.refuse_if_any_leased(std::slice::from_ref(&board), EditKind::Edit) {
        return Err(JoinRefusal::Plain(reason));
    }
    Ok((group, board))
}

/// Why `group` cannot take more steps of the board at `board` now, or
/// `None`: the board alone holds it, as its newest step, with nothing the
/// person undid to redo.
fn board_refusal(app: &Signex, board: &Path, group: UndoGroupId) -> Option<JoinRefusal> {
    let docs = &app.document_state;
    let number = group.get();
    let name = file_names(&[board.to_path_buf()]);
    // A parked board (its tab closed, kept for saving) takes no step.
    let engine = docs.board_engine(board).filter(|_| docs.has_pcb_tab(board));
    let Some(engine) = engine else {
        return Some(named(
            join_codes::JOIN_BOARD_CLOSED,
            format!("{name} is closed with unsaved edits kept for saving; reopen it to edit"),
        ));
    };
    if held_elsewhere(app, board, group) {
        return Some(named(
            join_codes::JOIN_OTHER_DOCUMENT,
            format!(
                "group {number} holds steps of another document, and a join adds only to a group of {name} alone"
            ),
        ));
    }
    if !engine.has_undo_group(group) {
        if engine.holds_group(group) {
            return Some(named(
                join_codes::JOIN_GROUP_UNDONE,
                format!("group {number} was undone on {name}"),
            ));
        }
        return Some(named(
            join_codes::JOIN_GROUP_GONE,
            format!("group {number} is no longer in the history of {name} (reverted or trimmed)"),
        ));
    }
    // A group that can no longer go back whole takes no more steps.
    if engine.is_group_trimmed(group) {
        return Some(named(
            join_codes::JOIN_GROUP_TRIMMED,
            format!(
                "group {number} lost its older steps to the undo depth on {name}, so it cannot go back whole"
            ),
        ));
    }
    let on_top = engine.next_undo_group() == Some(group)
        && engine.undo_group_top_len(group) == engine.undo_group_len(group);
    if !on_top {
        return Some(named(
            join_codes::JOIN_NOT_NEWEST,
            format!(
                "group {number} is not the newest step of {name}: a later step sits on top (an edit by the person or another command client)"
            ),
        ));
    }
    // A new step would drop what the person can redo.
    if engine.can_redo() {
        return Some(named(
            join_codes::JOIN_WOULD_DROP_REDO,
            format!(
                "{name} has a step the person undid and can redo, which a joined step would drop"
            ),
        ));
    }
    None
}

/// Whether a sheet or another board, open or parked, holds `group`.
fn held_elsewhere(app: &Signex, board: &Path, group: UndoGroupId) -> bool {
    let docs = &app.document_state;
    let other_board = |(path, engine): (&PathBuf, &signex_engine::pcb::BoardEngine)| {
        path != board && engine.holds_group(group)
    };
    docs.engines
        .values()
        .any(|engine| engine.holds_group(group))
        || docs.boards.iter().any(other_board)
        || docs.parked_pcb_boards.iter().any(other_board)
}

fn roll_back_joined_run(app: &mut Signex, mark: signex_engine::StepMark) -> JoinRollBack {
    let mut boards: Vec<PathBuf> = app.document_state.boards.keys().cloned().collect();
    boards.sort();
    let mut rolled = JoinRollBack {
        taken_back: Vec::new(),
        stuck: Vec::new(),
    };
    for board in boards {
        match app.discard_board_steps_after(&board, mark) {
            Ok(true) => rolled.taken_back.push(board),
            Ok(false) => {}
            Err(error) => {
                crate::diagnostics::log_error(
                    "A command joining an undo group did not land, and its board step could not be taken back",
                    &anyhow::anyhow!(error.to_string()),
                );
                rolled.stuck.push(board);
            }
        }
    }
    rolled
}
