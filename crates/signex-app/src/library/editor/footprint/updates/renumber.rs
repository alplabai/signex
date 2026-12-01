//! The Renumber Pads tool (mockup row 220). Each click of Click to renumber
//! is one undo step and Backspace undoes the last of them; Apply in
//! Re-enumerate writes every new number as one step. A pad that is an
//! instance of a pattern takes its number as a per-instance override of the
//! pattern, as "This pad" does; any other pad takes it directly.

use crate::library::editor::footprint::state::FootprintContent;
use signex_sketch::array::ArrayId;

use crate::app::FootprintDocument;
use crate::library::editor::footprint::renumber::{
    DoneClick, RenumberMode, RenumberMsg, RenumberSession,
};
use crate::library::editor::footprint::sketch_conflict::mutate_solve_or_revert;
use crate::library::editor::footprint::sketch_dispatch::report_solve_failure;
use crate::library::editor::footprint::state::{EditorMode, PadsTool};

/// The instance key of an override.
type InstanceKey = (ArrayId, u32, u32);

pub(super) fn apply(editor: &mut FootprintDocument, msg: RenumberMsg) {
    match msg {
        RenumberMsg::Started => start(editor),
        RenumberMsg::Finished | RenumberMsg::Cancelled => end(editor),
        RenumberMsg::Applied => apply_reenumeration(editor),
        RenumberMsg::PadClicked(idx) => click_pad(editor, idx),
        RenumberMsg::LastClickUndone => undo_last_click(editor),
        setting => edit_setting(editor, setting),
    }
    editor.gui.canvas_cache.clear();
}

/// Leave the tool; the numbers stay as they are.
pub(super) fn end(editor: &mut FootprintDocument) {
    editor.gui.state.renumber = None;
    editor.gui.canvas_cache.clear();
}

fn start(editor: &mut FootprintDocument) {
    if editor.gui.state.mode != EditorMode::Normal {
        return;
    }
    editor.gui.state.pads_tool = PadsTool::Select;
    editor.gui.state.context_menu = None;
    editor.gui.state.renumber = Some(Box::new(RenumberSession::default()));
}

fn edit_setting(editor: &mut FootprintDocument, msg: RenumberMsg) {
    let Some(session) = editor.gui.state.renumber.as_mut() else {
        return;
    };
    match msg {
        RenumberMsg::ModeChosen(mode) => session.mode = mode,
        RenumberMsg::StartEdited(text) => session.start = text,
        RenumberMsg::StepEdited(text) => session.step = text,
        RenumberMsg::PrefixEdited(text) => session.prefix = text,
        RenumberMsg::SuffixEdited(text) => session.suffix = text,
        RenumberMsg::OrderPicked(order) => session.order = order,
        RenumberMsg::CornerPicked(corner) => session.corner = corner,
        RenumberMsg::BgaRowsToggled(on) => session.bga_rows = on,
        RenumberMsg::SkipLettersToggled(on) => session.skip_letters = on,
        _ => {}
    }
}

fn click_pad(editor: &mut FootprintDocument, idx: usize) {
    let Some(session) = editor.gui.state.renumber.as_ref() else {
        return;
    };
    let (Some(label), Some(pad)) = (session.next_label(), editor.draft.content.pads.get(idx))
    else {
        return;
    };
    let at_mm = pad.position_mm;
    if session.mode != RenumberMode::Click || session.is_done_at(at_mm) {
        return;
    }
    let changed = apply_numbers(editor, &[(idx, label)]);
    let undo_depth = changed.then(|| editor.draft.history.undo_len());
    if let Some(session) = editor.gui.state.renumber.as_mut() {
        session.done.push(DoneClick { at_mm, undo_depth });
    }
}

fn undo_last_click(editor: &mut FootprintDocument) {
    let Some(session) = editor.gui.state.renumber.as_mut() else {
        return;
    };
    if session.mode != RenumberMode::Click {
        return;
    }
    let Some(done) = session.done.pop() else {
        return;
    };
    // Only the click's own step is undone; if anything was recorded since,
    // the click stays and the tool forgets it.
    if done.undo_depth == Some(editor.draft.history.undo_len()) {
        editor.undo();
    }
}

fn apply_reenumeration(editor: &mut FootprintDocument) {
    let Some(session) = editor.gui.state.renumber.as_ref() else {
        return;
    };
    if session.mode != RenumberMode::Reenumerate {
        return;
    }
    let selected = editor.gui.state.selected_pad_indices(&editor.draft.content);
    let preview = session.preview(&editor.draft.content.pads, &selected);
    if !preview.is_valid {
        return;
    }
    let changes: Vec<(usize, String)> = preview
        .rows
        .iter()
        .map(|row| (row.pad, row.after.clone()))
        .collect();
    apply_numbers(editor, &changes);
    editor.gui.state.renumber = None;
}

/// Give each pad of `changes` its number as one undo step. Returns whether
/// any number changed.
fn apply_numbers(editor: &mut FootprintDocument, changes: &[(usize, String)]) -> bool {
    let mut direct: Vec<(usize, String)> = Vec::new();
    let mut instances: Vec<(InstanceKey, String)> = Vec::new();
    for (idx, number) in changes {
        let Some(pad) = editor.draft.content.pads.get(*idx) else {
            continue;
        };
        if pad.number == *number {
            continue;
        }
        match super::pad_scope::patterned_instance(editor, pad) {
            Some(key) => instances.push((key, number.clone())),
            None => direct.push((*idx, number.clone())),
        }
    }
    if direct.is_empty() && instances.is_empty() {
        return false;
    }
    editor.record_edit(None, |editor| {
        if !direct.is_empty() {
            editor.with_parts(|_, content, primitive| {
                for (idx, number) in &direct {
                    if let Some(pad) = content.pads.get_mut(*idx) {
                        pad.number = number.clone();
                    }
                }
                FootprintContent::sync_pads_to_primitive(content, primitive);
            });
        }
        if !instances.is_empty() {
            let result = editor.with_parts(|state, content, footprint| {
                mutate_solve_or_revert(state, content, footprint, |footprint| {
                    let Some(sketch) = footprint.sketch.as_mut() else {
                        return;
                    };
                    for ((array, i, j), number) in &instances {
                        let mut held = sketch
                            .override_for(*array, *i, *j)
                            .cloned()
                            .unwrap_or_default();
                        held.number = Some(number.clone());
                        sketch.set_override(*array, *i, *j, held);
                    }
                })
            });
            if let Err(error) = &result {
                report_solve_failure(&mut editor.gui.state, error);
            }
        }
        editor.mark_dirty();
        editor.gui.canvas_cache.clear();
        true
    })
}

#[cfg(test)]
mod tests;
