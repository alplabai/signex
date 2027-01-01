//! The Text tool's commit as a plain-value method (#1930).

use signex_types::schematic::{Point, SCHEMATIC_PT_TO_MM, TextNote};

use super::super::super::*;
use crate::app::command::RunShown;
use crate::app::engine_ids::next_app_id;
use crate::app::handlers::dock::row_edit::row_edit;

impl Signex {
    /// What a Text-tool click places: a note reading `text` at `at` in the
    /// pre-placement form's look (rotation, size, justification and font,
    /// #3482), as a Label click takes it; the project defaults with no form.
    pub(crate) fn text_note_from_form(&self, at: Point, text: String) -> TextNote {
        text_note_from_form(self, at, text)
    }

    /// Place `text_note`, already snapped, by a click. Whether it was placed.
    pub(crate) fn place_text_note(&mut self, text_note: TextNote) -> bool {
        place_text_note(self, text_note)
    }
}

fn text_note_from_form(app: &Signex, at: Point, text: String) -> TextNote {
    let docs = &app.document_state;
    let note = docs.text_note_from_defaults(docs.edit_path(), next_app_id(), at, text);
    let note = with_ghost_colours(app, note);
    match app.document_view.panel_ctx.pre_placement.as_ref() {
        Some(pp) => TextNote {
            rotation: pp.rotation,
            font_size: f64::from(pp.font_size_pt) * SCHEMATIC_PT_TO_MM,
            justify_h: pp.justify_h,
            justify_v: pp.justify_v,
            font_family: app.document_state.placed_font_family_from_form(&pp.font),
            ..note
        },
        None => note,
    }
}

/// Copy Attributes leaves the copied note's own colours (#4368) and its
/// bold and italic (#4394 review) on the cursor ghost; the Text tool's own
/// ghost has none.
fn with_ghost_colours(app: &Signex, mut note: TextNote) -> TextNote {
    if let Some(ghost) = app.interaction_state.active_canvas().ghost_text.as_ref() {
        note.fill = ghost.fill;
        note.border_color = ghost.border_color;
        note.text_color = ghost.text_color;
        note.style = ghost.style;
    }
    note
}

fn place_text_note(app: &mut Signex, text_note: TextNote) -> bool {
    row_edit(
        app,
        RunShown::PLACED,
        vec![signex_engine::Command::PlaceTextNote { text_note }],
    )
}
