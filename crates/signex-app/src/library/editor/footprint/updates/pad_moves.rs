//! Moving and aligning given footprint pads (#3013): the one edit behind
//! Move Selection By's Move, Align Selection's Align and the
//! `footprint_move_pads` / `footprint_align_pads` commands. The dialogs
//! pass the selection; the commands pass the pads their `pad_numbers` operand
//! names. Each kept edit is one undo step; an edit that moves nothing
//! records no step and leaves the document clean.

use super::align_pads;
use crate::app::FootprintDocument;
use crate::library::editor::footprint::pad_to_sketch;
use crate::library::editor::footprint::state::FootprintContent;
use crate::library::editor::footprint::state::{AlignOp, EditorPad};

/// How many pads `op` needs: two to align, three to distribute.
pub(crate) fn pads_needed(op: AlignOp) -> usize {
    match op {
        AlignOp::DistributeH | AlignOp::DistributeV => 3,
        _ => 2,
    }
}

/// `indices` sorted, each once, and only those of a pad the editor has.
fn live_indices(editor: &FootprintDocument, indices: &[usize]) -> Vec<usize> {
    let mut live = indices.to_vec();
    live.sort_unstable();
    live.dedup();
    live.retain(|&i| i < editor.draft.content.pads.len());
    live
}

/// Mirror the pads at `indices` into the sketch, then re-sync the
/// footprint's pad list.
fn settle_moved(
    content: &mut FootprintContent,
    primitive: &mut signex_library::primitive::footprint::Footprint,
    indices: &[usize],
) {
    let moved: Vec<EditorPad> = indices
        .iter()
        .filter_map(|&i| content.pads.get(i).cloned())
        .collect();
    for snapshot in &moved {
        pad_to_sketch::mirror_move_pad_in_sketch(snapshot, primitive);
    }
    FootprintContent::sync_pads_to_primitive(content, primitive);
}

/// Move the pads at `indices` by (`dx`, `dy`) mm, one undo step. Returns
/// whether any pad was there to move.
pub(super) fn move_pads(
    editor: &mut FootprintDocument,
    indices: &[usize],
    dx: f64,
    dy: f64,
) -> bool {
    let indices = live_indices(editor, indices);
    // A zero offset moves nothing, so it records no step either.
    if indices.is_empty() || (dx == 0.0 && dy == 0.0) {
        return false;
    }
    editor.push_history();
    editor.with_parts(|_, content, primitive| {
        let moved = content.nudge_pads(&indices, dx, dy);
        settle_moved(content, primitive, &moved);
    });
    editor.gui.canvas_cache.clear();
    editor.mark_dirty();
    true
}

/// Apply `horizontal` and `vertical` to the pads at `indices` under one undo
/// step. An op the pads are too few for is skipped, as picking its own row
/// skips it; with none left nothing is recorded. Returns whether an op ran.
pub(super) fn align_pads_on_axes(
    editor: &mut FootprintDocument,
    indices: &[usize],
    horizontal: Option<AlignOp>,
    vertical: Option<AlignOp>,
) -> bool {
    let indices = live_indices(editor, indices);
    let applicable: Vec<AlignOp> = [horizontal, vertical]
        .into_iter()
        .flatten()
        .filter(|op| indices.len() >= pads_needed(*op))
        .collect();
    if applicable.is_empty() {
        return false;
    }
    editor.push_history();
    editor.with_parts(|state, content, primitive| {
        // The spacing ops read the grid step; the dialog's ops do not.
        let step = state.snap_options.grid_step_mm.max(0.001);
        for op in &applicable {
            align_pads(content, &indices, *op, step);
        }
        settle_moved(content, primitive, &indices);
    });
    editor.gui.canvas_cache.clear();
    editor.mark_dirty();
    true
}
