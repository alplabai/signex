//! What a run joining its client's undo group (#4166, `join_group`) came
//! to: once it landed, its board steps fold into the group's newest step, so
//! the group costs one step of the undo depth; a run that did not land, or
//! that only waits for its reads, takes back what it recorded, so the group
//! is as it was, unless a board cannot take its steps back
//! (`JoinRollBack::stuck`). A route or a drag that waits for its DRC check
//! landed and folds at once: the check never takes the edit back. The rules
//! are in `docs/AGENT_EDITS.md`, "Joining an undo group".

use signex_commands::catalog::join_codes;
use signex_engine::{StepMark, UndoGroupId};

use super::join_group::JoinRollBack;
use super::{RefusalCause, RequestOutcome};
use crate::app::Signex;

/// `outcome` of a run that joins `join`, whose steps were recorded after
/// `mark`, with the group it landed in.
pub(super) fn landed_joined(
    app: &mut Signex,
    outcome: RequestOutcome,
    mark: StepMark,
    join: UndoGroupId,
) -> RequestOutcome {
    match outcome {
        RequestOutcome::Ran { undo_group: None } => match fold(app, mark, join) {
            Ok(undo_group) => RequestOutcome::Ran { undo_group },
            Err(refusal) => refusal,
        },
        RequestOutcome::Answered {
            data,
            undo_group: None,
        } => match fold(app, mark, join) {
            Ok(undo_group) => RequestOutcome::Answered { data, undo_group },
            Err(refusal) => refusal,
        },
        // The edit landed and waits only for its check: it is accepted.
        RequestOutcome::Waiting { ticket } if app.owes_copper_check(ticket) => {
            match fold(app, mark, join) {
                Ok(Some(group)) => {
                    app.note_copper_check_group(ticket, group);
                    RequestOutcome::Waiting { ticket }
                }
                Ok(None) => RequestOutcome::Waiting { ticket },
                Err(refusal) => {
                    app.forget_copper_check(ticket);
                    refusal
                }
            }
        }
        // It waits for its reads: nothing it recorded is kept, and it joins
        // when it runs, checked again then. A board that kept the change
        // has moved under the wait, so the request is refused now instead.
        RequestOutcome::Waiting { ticket } => {
            let rolled = app.roll_back_joined_run(mark);
            if rolled.stuck.is_empty() {
                return RequestOutcome::Waiting { ticket };
            }
            let reason = "the command did not wait for its reads, as what it recorded could not all be taken back";
            let reason = with_stuck_boards(reason.to_string(), &rolled);
            RequestOutcome::refused(reason, RefusalCause::NotAvailable)
        }
        // It did not land: the board steps it recorded go back.
        RequestOutcome::Refused { reason, cause } => {
            let rolled = app.roll_back_joined_run(mark);
            let reason = with_stuck_boards(reason, &rolled);
            RequestOutcome::Refused { reason, cause }
        }
        RequestOutcome::Failed(why) => {
            let rolled = app.roll_back_joined_run(mark);
            RequestOutcome::Failed(with_stuck_boards(why, &rolled))
        }
        other => other,
    }
}

/// `reason` ending with each board the run's steps could not be taken back
/// on, which may still hold its change; as it was when every board went
/// back. The code a refusal noted is kept: this only adds at the end.
pub(super) fn with_stuck_boards(reason: String, rolled: &JoinRollBack) -> String {
    match rolled.stuck_note() {
        Some(note) => format!("{reason}; {note}"),
        None => reason,
    }
}

/// Fold the run's steps into `join`: the group, or `None` when it recorded
/// none. A fold any board refuses takes the whole run's steps back and
/// refuses the run: the boards, their dirty marks and both stacks are as
/// before, but each board the run touched is at a new revision (a revision
/// is never given back), which the reason names.
fn fold(
    app: &mut Signex,
    mark: StepMark,
    join: UndoGroupId,
) -> Result<Option<UndoGroupId>, RequestOutcome> {
    match app.document_state.fold_joined_steps(mark, join) {
        Ok(true) => Ok(Some(join)),
        Ok(false) => Ok(None),
        Err(why) => {
            let rolled = app.roll_back_joined_run(mark);
            (app.document_state).note_refusal_code(join_codes::JOIN_NOT_FOLDED);
            let at: Vec<String> = (rolled.taken_back.iter())
                .map(|board| {
                    let name = board.file_name().unwrap_or(board.as_os_str());
                    let revision = app.board_revision(board);
                    format!("{} is at revision {revision}", name.display())
                })
                .collect();
            let reason = if rolled.stuck.is_empty() {
                format!(
                    "the command could not join group {}: {why}; its steps were taken back and the board, its unsaved mark and its undo and redo steps are as before, but the revision moved ({}): read the board again before the next edit",
                    join.get(),
                    at.join(", ")
                )
            } else {
                let moved = if at.is_empty() {
                    String::new()
                } else {
                    format!(", and the revision moved ({})", at.join(", "))
                };
                format!(
                    "the command could not join group {}: {why}; its steps were taken back only where they could be{moved}",
                    join.get()
                )
            };
            let reason = with_stuck_boards(reason, &rolled);
            Err(RequestOutcome::refused(reason, RefusalCause::NotAvailable))
        }
    }
}
