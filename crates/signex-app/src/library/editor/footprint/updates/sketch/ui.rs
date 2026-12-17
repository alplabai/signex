//! Footprint sketch updates — selection & tool/mode UI concern.
//!
//! Carved out of the monolithic `sketch::apply` (ADR-0001 D1/D2). `apply`
//! is a thin router; each variant delegates to one named per-action fn
//! below (object→action, ADR-0001 D2).

use crate::library::messages::FootprintEditorMsg;

pub(in crate::library::editor::footprint::updates) fn apply(
    editor: &mut crate::app::FootprintDocument,
    msg: FootprintEditorMsg,
) {
    match msg {
        FootprintEditorMsg::SketchSelectMany(ids) => select_many(editor, ids),
        FootprintEditorMsg::SketchSetTool(tool) => set_tool(editor, tool),
        FootprintEditorMsg::SketchLinetypePicked(linetype) => pick_linetype(editor, linetype),
        FootprintEditorMsg::SketchToolEscape => tool_escape(editor),
        FootprintEditorMsg::SketchSelect { id, shift } => select(editor, id, shift),
        FootprintEditorMsg::SketchDimensionInput(s) => dimension_input(editor, s),
        _ => unreachable!("non-selection & tool/mode UI sketch variant routed to sketch_ui.rs"),
    }
}

// v0.27 — Sketch-mode multi-select replacement. First entity is primary
// (drives the inspector + DOF overlay focus); the second slots into the
// secondary (used by the constraint submenu's "two entities" pairing);
// the rest land in extras. Empty list deselects everything.
fn select_many(
    editor: &mut crate::app::FootprintDocument,
    ids: Vec<signex_sketch::id::SketchEntityId>,
) {
    if ids.is_empty() {
        editor.gui.state.selected_sketch = None;
        editor.gui.state.selected_sketch_secondary = None;
        editor.gui.state.selected_sketch_extra.clear();
    } else {
        editor.gui.state.selected_sketch = Some(ids[0]);
        editor.gui.state.selected_sketch_secondary = ids.get(1).copied();
        editor.gui.state.selected_sketch_extra = ids.iter().skip(2).copied().collect();
        drop_selected_pattern(editor);
    }
    editor.gui.canvas_cache.clear();
}

fn set_tool(
    editor: &mut crate::app::FootprintDocument,
    tool: crate::library::editor::footprint::state::SketchTool,
) {
    editor.gui.state.active_tool = tool;
    editor.gui.state.tool_pending = crate::library::editor::footprint::state::ToolPending::Idle;
    // A guide armed from the Guides + would take the tool's first click,
    // so a tool pick drops it, as on the board (#2727).
    editor.gui.state.guide_add.cancel();
    editor.gui.canvas_cache.clear();
}

fn pick_linetype(
    editor: &mut crate::app::FootprintDocument,
    linetype: crate::library::editor::footprint::sketch_mode::SketchLinetype,
) {
    linetype.apply_to(&mut editor.gui.state);
    editor.gui.canvas_cache.clear();
}

fn tool_escape(editor: &mut crate::app::FootprintDocument) {
    editor.gui.state.tool_pending = crate::library::editor::footprint::state::ToolPending::Idle;
    // v0.24 Track D — leaving the gesture also drops any
    // numeric buffer the user had been typing. Otherwise a
    // half-typed length would leak across to a freshly-started
    // tool gesture.
    editor.gui.state.placement_input = None;
    // v0.14-footprint — clear every stashed dimension field too.
    editor.gui.state.placement_input_others.clear();
    editor.gui.canvas_cache.clear();
}

fn select(
    editor: &mut crate::app::FootprintDocument,
    id: Option<signex_sketch::id::SketchEntityId>,
    shift: bool,
) {
    // None clears every selection slot. Some(id) without
    // shift replaces primary; with shift adds to secondary
    // (or replaces secondary with the new id).
    //
    // v0.14 — clear `selected_sketch_extra` (the rubber-band
    // multi-select set) on every single-click select. Without
    // this, clicking empty space (or a single entity) after a
    // rubber-band left the box-selected extras flagged
    // selected, so they kept rendering in the orange selection
    // colour instead of the blue idle DOF colour — the
    // "unselected shape stays orange" bug. A single click is
    // always a fresh selection, so the extras never carry over.
    editor.gui.state.selected_sketch_extra.clear();
    match (id, shift) {
        (None, _) => {
            editor.gui.state.selected_sketch = None;
            editor.gui.state.selected_sketch_secondary = None;
        }
        (Some(new_id), false) => {
            editor.gui.state.selected_sketch = Some(new_id);
            editor.gui.state.selected_sketch_secondary = None;
            drop_selected_pattern(editor);
        }
        (Some(new_id), true) => {
            if editor.gui.state.selected_sketch.is_none() {
                editor.gui.state.selected_sketch = Some(new_id);
            } else if editor.gui.state.selected_sketch != Some(new_id) {
                editor.gui.state.selected_sketch_secondary = Some(new_id);
            }
            drop_selected_pattern(editor);
        }
    }
    editor.gui.canvas_cache.clear();
}

/// Selecting an entity drops the selected pattern (#2859), so a tool armed
/// next (Mirror, a pattern tool) never takes a pattern picked earlier. A
/// glyph click selects its pattern after its source.
fn drop_selected_pattern(editor: &mut crate::app::FootprintDocument) {
    editor.gui.state.sketch_overlay.selected_pattern = None;
}

fn dimension_input(editor: &mut crate::app::FootprintDocument, s: String) {
    editor.gui.state.dimension_input = s;
}
