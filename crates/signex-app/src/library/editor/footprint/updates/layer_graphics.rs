//! Footprint editor — the graphics on other board layers (#3133): their
//! selection (a click or a box), their deletion with the rest of the
//! selection, and the Layers panel rows that hide them per layer.

use crate::library::editor::footprint::layers::FpSide;
use crate::library::messages::FootprintEditorMsg;

pub(super) fn apply(editor: &mut crate::app::FootprintDocument, msg: FootprintEditorMsg) {
    match msg {
        FootprintEditorMsg::SelectLayerGraphics(picked) => select(editor, picked),
        FootprintEditorMsg::SelectBoxed {
            pads,
            layer_graphics,
        } => {
            super::selection::apply(editor, FootprintEditorMsg::SelectPads(pads));
            set_selection(editor, layer_graphics);
        }
        _ => unreachable!("non-layer-graphic variant routed to layer_graphics::apply"),
    }
}

/// A click: these entries alone, with no pad or silk selected.
fn select(editor: &mut crate::app::FootprintDocument, picked: Vec<usize>) {
    if !picked.is_empty() {
        editor.gui.state.selected_pad = None;
        editor.gui.state.selected_pads_extra.clear();
        editor.gui.state.selected_silk_f = None;
    }
    set_selection(editor, picked);
}

fn set_selection(editor: &mut crate::app::FootprintDocument, mut picked: Vec<usize>) {
    let count = editor.primitive().layer_graphics.len();
    picked.retain(|&i| i < count);
    picked.sort_unstable();
    picked.dedup();
    editor.gui.state.selected_layer_graphics = picked;
    editor.gui.canvas_cache.clear();
}

/// Remove the selected entries, part of the Delete of the whole selection
/// (one undo step with it). Whether any went.
pub(super) fn delete_selected(editor: &mut crate::app::FootprintDocument) -> bool {
    let mut victims = std::mem::take(&mut editor.gui.state.selected_layer_graphics);
    victims.sort_unstable_by(|a, b| b.cmp(a));
    victims.dedup();
    let graphics = &mut editor.primitive_mut().layer_graphics;
    let mut any = false;
    for idx in victims {
        if idx < graphics.len() {
            graphics.remove(idx);
            any = true;
        }
    }
    any
}

/// The eye of an other-layer row: show or hide the graphics on `id`.
/// `false` when no graphic of the footprint is on `id`.
pub(super) fn toggle_layer(editor: &mut crate::app::FootprintDocument, id: &str) -> bool {
    let used = editor
        .primitive()
        .layer_graphics
        .iter()
        .any(|g| g.layer.as_str() == id);
    if !used {
        return false;
    }
    let hidden = &mut editor.gui.state.hidden_layer_ids;
    match hidden.iter().position(|h| h == id) {
        Some(at) => {
            hidden.remove(at);
        }
        None => hidden.push(id.to_string()),
    }
    // A hidden graphic cannot stay selected.
    let primitive_layers: Vec<String> = editor
        .primitive()
        .layer_graphics
        .iter()
        .map(|g| g.layer.0.clone())
        .collect();
    let hidden = editor.gui.state.hidden_layer_ids.clone();
    editor
        .gui
        .state
        .selected_layer_graphics
        .retain(|&i| primitive_layers.get(i).is_some_and(|l| !hidden.contains(l)));
    true
}

/// Show all: every other layer shown. Top side only: the bottom-side ones
/// hidden, as the fixed bottom layers are.
pub(super) fn apply_preset(editor: &mut crate::app::FootprintDocument, top_side_only: bool) {
    let mut hidden: Vec<String> = Vec::new();
    if top_side_only {
        for g in &editor.primitive().layer_graphics {
            let bottom =
                crate::library::editor::footprint::layers::layer_graphic_side(g) == FpSide::Bottom;
            if bottom && !hidden.contains(&g.layer.0) {
                hidden.push(g.layer.0.clone());
            }
        }
    }
    editor.gui.state.hidden_layer_ids = hidden;
    editor.gui.state.selected_layer_graphics.clear();
}
