//! `restore_revisions` on a board (#3915): the whole board put back to the
//! state it held at a revision as one labelled undo step of its own history
//! (`BoardCommand::ReplaceBoard`), and every view of it refreshed as after
//! an undo. See `docs/AGENT_EDITS.md`, "Restoring revisions".

use std::path::Path;

use signex_engine::pcb::{BoardAtRevisionError, BoardCommand};

use super::apply::file_name;
use crate::app::Signex;
use crate::app::state::pcb_edit::CheckedStep;

/// Why a board was not put back. Nothing changed.
pub(super) enum BoardRestoreRefusal {
    /// The revision is older than the undo steps the board keeps.
    Dropped,
    Other(String),
}

/// Why the person's work under way on the board at `path` stops a restore:
/// a board sketch open on it would write its copy over the board put back,
/// and a restore would drop what is typed or drawn and not yet on the board
/// (`person_busy_on_board`), as the sheet and row restores refuse.
pub(super) fn board_busy(app: &Signex, path: &Path, name: &str) -> Option<String> {
    let sketch = app.interaction_state.board_sketch.as_ref();
    sketch
        .filter(|session| session.board_path == path)
        .map(|_| {
            format!(
                "{name} has its board sketch open; nothing was changed. Ask the person to close it"
            )
        })
        .or_else(|| app.person_busy_on_board(path).map(str::to_string))
}

/// Put the board at `path` back to `revision`. `Ok(false)` when it is
/// still in that state, so nothing was done.
pub(super) fn restore_board(
    app: &mut Signex,
    path: &Path,
    name: &str,
    revision: u64,
) -> Result<bool, BoardRestoreRefusal> {
    let Some(engine) = app.document_state.board_engine(path) else {
        return Err(BoardRestoreRefusal::Other(format!("{name} is not loaded")));
    };
    let board = match engine.board_at_revision(revision) {
        Ok(Some(board)) => board,
        Ok(None) => return Ok(false),
        Err(BoardAtRevisionError::Dropped) => return Err(BoardRestoreRefusal::Dropped),
        Err(BoardAtRevisionError::Replay(why)) => {
            return Err(BoardRestoreRefusal::Other(format!(
                "{name}: {why}; nothing was changed"
            )));
        }
    };
    let label = super::step_label::command_on("restore_revisions", &file_name(path));
    let step = CheckedStep {
        label: &label,
        expected_revision: engine.revision(),
    };
    let command = BoardCommand::ReplaceBoard {
        board: Box::new(board),
    };
    app.execute_board_commands(path, vec![command], Some(step))
        .map_err(|why| BoardRestoreRefusal::Other(format!("{why}; nothing was changed")))?;
    // Typed text was refused (`board_busy`); as after an undo, any draft
    // state left of the old board goes with it.
    app.drop_pcb_footprint_draft_of(path);
    app.interaction_state.pcb_primitive.drop_drafts_of(path);
    Ok(true)
}
