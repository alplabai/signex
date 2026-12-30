//! The String tool (#2373): each click places a board string on the active
//! copper, overlay, mechanical or documentation layer
//! (`PcbLayer::takes_text`; on copper, copper of no net, #2883), as one
//! undo step, with the text, height and turn set in Properties (#2393),
//! else the catalog's new-string text at the default size.

use signex_i18n::{ids, t};
use signex_types::pcb::{BoardText, PcbBoard, Point};
use uuid::Uuid;

use crate::app::Signex;
use crate::app::engine_ids::next_app_id;

impl Signex {
    /// The string a click at `at` places on the board in view, named `id`;
    /// `None` without a board in view or on a layer that takes no text.
    fn string_at(&self, id: Uuid, at: Point) -> Option<BoardText> {
        string_at(self, id, at)
    }

    /// A String click at `at`: place a string there, or say in the Messages
    /// panel which layers take one.
    pub(super) fn string_clicked(&mut self, at: Point) {
        string_clicked(self, at)
    }

    /// The string the next click places, added to `preview`.
    pub(super) fn string_preview(&self, cursor: Point, preview: &mut PcbBoard) {
        string_preview(self, cursor, preview)
    }
}

fn string_at(app: &Signex, id: Uuid, at: Point) -> Option<BoardText> {
    let path = app.active_tab_path()?;
    let layer = app.pcb_layer_view(&path).active();
    let fallback = t!(app.ui_state.i18n, ids::PCB_TOOL_STRING_TEXT).into_string();
    app.interaction_state
        .pcb_tool_defaults
        .text(id, at, layer, fallback)
}

fn string_clicked(app: &mut Signex, at: Point) {
    let Some(text) = app.string_at(next_app_id(), at) else {
        let note = t!(app.ui_state.i18n, ids::PCB_TOOL_STRING_NEEDS_TEXT_LAYER);
        app.note_board_tool(note.into_string());
        return;
    };
    let name = t!(app.ui_state.i18n, ids::PCB_TOOL_STRING).into_string();
    app.run_placement(&name, Ok(vec![signex_engine::pcb::draw::place_text(text)]));
}

fn string_preview(app: &Signex, cursor: Point, preview: &mut PcbBoard) {
    preview.texts.extend(app.string_at(Uuid::nil(), cursor));
}
