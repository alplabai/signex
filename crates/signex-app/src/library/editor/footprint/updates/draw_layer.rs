//! Footprint editor — the layer the drawing tools draw on (#3205): picking
//! it, placing a graphic on it, and refusing copper.

use signex_library::primitive::footprint::FpGraphic;
use signex_types::pcb_layer::PcbLayer;

use crate::library::editor::footprint::state::draw_layer::push_on_layer;
use crate::library::messages::FootprintEditorMsg;

pub(super) fn apply(editor: &mut crate::app::FootprintDocument, msg: FootprintEditorMsg) {
    match msg {
        FootprintEditorMsg::DrawLayerPicked(layer) => pick(editor, layer),
        _ => unreachable!("non-draw-layer variant routed to draw_layer::apply"),
    }
}

/// A Layers panel row was clicked. A gesture under way belongs to the old
/// layer, so it ends with nothing drawn.
fn pick(editor: &mut crate::app::FootprintDocument, layer: PcbLayer) {
    let state = &mut editor.gui.state;
    if state.draw_layer == layer {
        return;
    }
    state.draw_layer = layer;
    state.track_first = None;
    state.place_arc_pending = crate::library::editor::footprint::state::PlaceArcPending::Idle;
    state.place_polygon_vertices.clear();
    editor.gui.canvas_cache.clear();
}

/// Whether the draw layer is copper. Says why on the Messages panel when it
/// is, so the tool that asked draws nothing.
pub(super) fn refuses_copper(editor: &crate::app::FootprintDocument) -> bool {
    let layer = editor.gui.state.draw_layer;
    if !layer.is_copper() {
        return false;
    }
    crate::diagnostics::log_warning(copper_refused_line(&signex_i18n::I18n::en_us(), layer));
    true
}

/// The Messages line for a drawing tool used on a copper draw layer. English
/// under any UI language, as the other editor log lines.
pub(super) fn copper_refused_line(i18n: &signex_i18n::I18n, layer: PcbLayer) -> String {
    let name =
        crate::library::editor::footprint::layers::draw_layer_name(i18n, layer).into_string();
    i18n.message_plain(
        signex_i18n::ids::EDITORS_FOOTPRINT_DRAW_LAYER_COPPER_REFUSED,
        &[("layer", name.as_str().into())],
    )
}

/// Put `graphic` on the draw layer. `false`, with a Messages line and the
/// footprint untouched, when the draw layer is copper.
pub(super) fn place(editor: &mut crate::app::FootprintDocument, graphic: FpGraphic) -> bool {
    if refuses_copper(editor) {
        return false;
    }
    let layer = editor.gui.state.draw_layer;
    push_on_layer(editor.primitive_mut(), layer, graphic)
}

/// Whether `msg` is a drawing tool's message that does nothing because the
/// draw layer is copper: its attempt records no undo step.
pub(super) fn is_refused_draw(
    editor: &crate::app::FootprintDocument,
    msg: &FootprintEditorMsg,
) -> bool {
    editor.gui.state.draw_layer.is_copper()
        && matches!(
            msg,
            FootprintEditorMsg::TrackClick { .. }
                | FootprintEditorMsg::ArcClick { .. }
                | FootprintEditorMsg::PolygonClick { .. }
                | FootprintEditorMsg::AddText { .. }
                | FootprintEditorMsg::AddTextFrame { .. }
        )
}
