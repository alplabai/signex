//! Track Properties for a differential pair (#2585, mockup row 95): the
//! pair, the paired net and the gap between the two tracks' copper, and a
//! Width that reaches both tracks of the pair. The pair is the router's
//! (`diff_pair_of`), the coupled track and the gap are
//! `signex_engine::pcb::route::pair_tracks`; nothing here measures
//! geometry. `set_diff_pair_width` is planned in the core
//! (`state/commands/pair_width.rs`), which also says what Width reaches.

use std::collections::HashSet;
use std::path::Path;

use pcb_geom::ItemRef;
use signex_engine::pcb::primitive_edit::{TrackEdit, track_edit_command};
use signex_engine::pcb::route::{pair_name, shared_gap_mm, with_partners};
use signex_i18n::{ids, t};
use signex_types::net_class::NetClass;
use signex_types::pcb::{PcbBoard, Segment};
use uuid::Uuid;

use crate::app::Signex;
use crate::app::state::commands::pair_width::{pair_net_names, pair_of_tracks, pair_reach};
use crate::app::state::pcb_edit::CheckedStep;
use crate::panels::pcb_primitive_properties::{PairFacts, PrimitiveTarget};

/// What the Track panel shows of the pair `tracks` belong to.
pub(super) fn pair_facts(
    board: &PcbBoard,
    classes: &[NetClass],
    tracks: &[&Segment],
) -> Option<PairFacts> {
    let pair = pair_of_tracks(board, classes, tracks)?;
    let (positive, negative) = pair_net_names(board, pair);
    let has = |net: u32| tracks.iter().any(|s| s.net == net);
    let paired_net = match (has(pair.positive), has(pair.negative)) {
        (true, false) => Some(negative.clone()),
        (false, true) => Some(positive.clone()),
        _ => None,
    };
    let ids: Vec<Uuid> = tracks.iter().map(|s| s.uuid).collect();
    Some(PairFacts {
        name: pair_name(&positive, &negative),
        paired_net,
        gap_mm: shared_gap_mm(board, pair, &ids),
        tracks: with_partners(board, pair, &ids),
        positive,
        negative,
    })
}

impl Signex {
    /// Enter in Width on a pair's tracks: both tracks of the pair take the
    /// width. `false` when the target is not a pair's tracks, so the plain
    /// track edit runs instead.
    pub(super) fn widen_pair_tracks(&mut self, target: &PrimitiveTarget, width: f64) -> bool {
        widen_pair_tracks(self, target, width)
    }

    /// Give `tracks` on the board at `path` the width `width_mm`, as one
    /// board undo step labelled Width, marked as a Properties edit for the
    /// Command Log, as every panel edit is.
    fn set_pair_width(
        &mut self,
        path: &Path,
        tracks: &[Uuid],
        width_mm: f64,
    ) -> Result<(), String> {
        set_pair_width(self, path, tracks, width_mm)
    }
}

fn widen_pair_tracks(app: &mut Signex, target: &PrimitiveTarget, width: f64) -> bool {
    if target.is_placement() {
        return false;
    }
    let tracks: Vec<Uuid> = target
        .items
        .iter()
        .filter_map(|item| match item {
            ItemRef::Track(id) => Some(*id),
            _ => None,
        })
        .collect();
    if tracks.len() != target.items.len() {
        return false;
    }
    let path = &target.board;
    let reached = (app.document_state.pcb_board(path))
        .and_then(|board| pair_reach(board, app.board_net_classes(path), &tracks));
    let Some((_, reach)) = reached else {
        return false;
    };
    if let Err(why) = app.set_pair_width(path, &reach, width) {
        app.refuse_primitive_edit(ids::PCB_PRIM_WIDTH, why);
    }
    true
}

fn set_pair_width(
    app: &mut Signex,
    path: &Path,
    tracks: &[Uuid],
    width_mm: f64,
) -> Result<(), String> {
    let Some(engine) = app.document_state.board_engine(path) else {
        return Err(crate::app::BoardEditError::NotLoaded(path.to_path_buf()).to_string());
    };
    let board = engine.board();
    if board.unknown.newer_minor_source.is_some() {
        return Err(t!(app.ui_state.i18n, ids::PCB_PRIM_READ_ONLY).into_string());
    }
    let revision = engine.revision();
    let command = track_edit_command(board, tracks, TrackEdit::Width(width_mm))
        .map_err(|refusal| refusal.to_string())?;
    let Some(command) = command else {
        return Ok(());
    };
    let label = t!(app.ui_state.i18n, ids::PCB_PRIM_WIDTH).into_string();
    let step = CheckedStep {
        label: &label,
        expected_revision: revision,
    };
    app.ui_state.command_replay.mark_board_properties_edit();
    app.execute_board_commands(path, vec![command], Some(step))
        .map_err(|error| error.to_string())?;
    Ok(())
}

/// The tracks selected on the board at `path`, in board order; none when the
/// selection is another board's.
pub(crate) fn selected_tracks_on(app: &Signex, path: &Path) -> Vec<Uuid> {
    let state = &app.interaction_state.pcb_selection;
    if state.document() != Some(path) {
        return Vec::new();
    }
    let Some(board) = app.document_state.pcb_board(path) else {
        return Vec::new();
    };
    let selected: HashSet<Uuid> = (state.selection().items())
        .filter_map(|item| match item {
            ItemRef::Track(id) => Some(id),
            _ => None,
        })
        .collect();
    (board.segments.iter())
        .map(|s| s.uuid)
        .filter(|id| selected.contains(id))
        .collect()
}

#[cfg(test)]
#[path = "pair_tests.rs"]
mod tests;
