//! An edit that reaches a pour still holding its source file's fill
//! (#4540, `Zone::source_fill`) drops that stored copper in the same undo
//! step, so the pour fills as usual from then on and one Undo puts both
//! back. Which pours an edit reaches is `pcb_geom::source_fills_touched`;
//! an untouched marked pour keeps its stored copper. Repour drops it on its
//! own (`pour_edit::refill_pours`).

use signex_types::pcb::{PcbBoard, Zone};

use super::command::{BoardCommand, BoardPatch};
use super::dimension_refit::follow_up;
use super::error::BoardCommandError;
use super::items::BoardItem;

/// The board as it is before an edit, for [`release_touched`]: a copy
/// only while a pour holds its source file's fill, so an ordinary board
/// pays nothing.
pub(super) fn board_before(board: &PcbBoard) -> Option<PcbBoard> {
    board
        .zones
        .iter()
        .any(Zone::has_source_fill)
        .then(|| board.clone())
}

/// After an edit run from `before`, drop the stored fill of every marked
/// pour the edit reached, as a follow-up in the same step; nothing without
/// `before` or when it reached none. A locked pour is reached too: its
/// stored fill is fill state, not a setting (`lock::check_unlock_only`).
pub(super) fn release_touched(
    board: &mut PcbBoard,
    before: Option<&PcbBoard>,
    inverses: Vec<BoardCommand>,
    patches: Vec<BoardPatch>,
) -> Result<(Vec<BoardCommand>, Vec<BoardPatch>), BoardCommandError> {
    let Some(before) = before else {
        return Ok((inverses, patches));
    };
    let touched = pcb_geom::source_fills_touched(before, board);
    if touched.is_empty() {
        return Ok((inverses, patches));
    }
    let items = (board.zones.iter())
        .filter(|zone| touched.contains(&zone.uuid))
        .map(|zone| {
            BoardItem::Zone(Zone {
                source_fill: None,
                ..zone.clone()
            })
        })
        .collect();
    follow_up(
        board,
        inverses,
        patches,
        BoardCommand::ReplaceItems { items },
    )
}

#[cfg(test)]
#[path = "source_fill_tests.rs"]
mod tests;
