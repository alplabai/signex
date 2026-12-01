//! "Replace outline / Keep outline" for a shape pick on a pad whose outline
//! is a sketch profile (mockup row 219). The profile is the pad's copper and
//! is drawn in sketch mode only, so a shape pick from the Pads view waits for
//! the answer: Keep drops the pick, Replace gives the pad the picked shape in
//! the sketch (one undo step) and frees the profile. Other edits of the pad
//! never come here and keep the outline.

use signex_library::PadShape as LibPadShape;
use signex_sketch::attr::PadShape as SketchPadShape;

use crate::app::FootprintDocument;
use crate::library::editor::footprint::pad_to_sketch::{
    is_sketch_profile_pad, mirror_pad_attrs_into_sketch,
};
use crate::library::editor::footprint::sketch_conflict::mutate_solve_or_revert;
use crate::library::editor::footprint::sketch_dispatch::report_solve_failure;
use crate::library::editor::footprint::state::pad_scope::CustomShapeChange;

/// Hold the pick of `shape` for pad `idx` when the pad's outline is a sketch
/// profile and the pick changes the shape: the question opens and `true`
/// comes back, so the caller does not apply the pick.
pub(crate) fn hold_custom_shape_change(
    editor: Option<&mut FootprintDocument>,
    idx: usize,
    shape: &LibPadShape,
) -> bool {
    let Some(editor) = editor else {
        return false;
    };
    let Some(pad) = editor.draft.content.pads.get(idx) else {
        return false;
    };
    if pad.shape == *shape || !is_sketch_profile_pad(pad, editor.primitive()) {
        return false;
    }
    // A profile pad always has its sketch point (`is_sketch_profile_pad`).
    let Some(pad_entity) = pad.sketch_entity_id else {
        return false;
    };
    editor.gui.state.custom_shape_change = Some(Box::new(CustomShapeChange {
        pad_entity,
        shape: shape.clone(),
    }));
    editor.gui.canvas_cache.clear();
    true
}

/// Carry out the answer to the open question.
pub(super) fn apply(editor: &mut FootprintDocument, replace: bool) {
    let Some(held) = editor.gui.state.custom_shape_change.take() else {
        return;
    };
    editor.gui.canvas_cache.clear();
    if !replace {
        return;
    }
    // Find the pad again: an undo, a delete or a bake may have moved or
    // removed it since the pick; a pad that is gone drops the pick.
    let centre = held.pad_entity;
    let Some(mut pad) = editor
        .draft
        .content
        .pads
        .iter()
        .find(|pad| pad.sketch_entity_id == Some(centre))
        .cloned()
    else {
        return;
    };
    pad.shape = held.shape;
    editor.record_edit(None, |editor| {
        let before = editor.primitive().sketch.clone();
        let solved = editor.with_parts(|state, content, fp| {
            mutate_solve_or_revert(state, content, fp, |fp| {
                let Some(sketch) = fp.sketch.as_mut() else {
                    return;
                };
                // The mirror never overwrites a profile: free the pad first.
                if let Some(attr) = sketch
                    .entities
                    .iter_mut()
                    .find(|e| e.id == centre)
                    .and_then(|e| e.pad.as_mut())
                {
                    attr.shape = SketchPadShape::Rect;
                }
                mirror_pad_attrs_into_sketch(std::slice::from_ref(&pad), sketch);
            })
        });
        if let Err(error) = &solved {
            report_solve_failure(&mut editor.gui.state, error);
        }
        let changed = editor.primitive().sketch != before;
        if changed {
            editor.mark_dirty();
        }
        changed
    });
}

#[cfg(test)]
#[path = "custom_shape_tests.rs"]
mod tests;
