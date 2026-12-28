//! The Text tool's commit as a plain-value method (#1930).

use signex_types::schematic::{HAlign, Point, SCHEMATIC_PT_TO_MM, TextNote, VAlign};

use super::super::super::*;

impl Signex {
    /// Place a text note reading `text` at `at`, already snapped, in the
    /// project's default text size and font (#2026). Whether it was placed.
    /// What an agent or CLI run places; it never reads the form (#2326).
    pub(crate) fn place_text_at(&mut self, at: Point, text: String) -> bool {
        place_text_at(self, at, text)
    }

    /// What a Text-tool click places: a note reading `text` at `at` in the
    /// pre-placement form's look (rotation, size, justification and font,
    /// #3482), as a Label click takes it; the project defaults with no form.
    pub(crate) fn text_note_from_form(&self, at: Point, text: String) -> TextNote {
        text_note_from_form(self, at, text)
    }

    /// A note reading `text` at `at` in the look the project defaults give
    /// the sheet the edit targets: unrotated, the default text size and font,
    /// left justified.
    pub(crate) fn text_note_from_defaults(&self, at: Point, text: String) -> TextNote {
        text_note_from_defaults(self, at, text)
    }

    /// Place `text_note`, already snapped. Whether it was placed.
    pub(crate) fn place_text_note(&mut self, text_note: TextNote) -> bool {
        place_text_note(self, text_note)
    }
}

fn place_text_at(app: &mut Signex, at: Point, text: String) -> bool {
    let text_note = app.text_note_from_defaults(at, text);
    app.place_text_note(text_note)
}

fn text_note_from_form(app: &Signex, at: Point, text: String) -> TextNote {
    let note = app.text_note_from_defaults(at, text);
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

/// Copy Attributes leaves the copied note's own colours on the cursor ghost
/// (#4368); the Text tool's own ghost has none.
fn with_ghost_colours(app: &Signex, mut note: TextNote) -> TextNote {
    if let Some(ghost) = app.interaction_state.active_canvas().ghost_text.as_ref() {
        note.fill = ghost.fill;
        note.border_color = ghost.border_color;
        note.text_color = ghost.text_color;
    }
    note
}

fn text_note_from_defaults(app: &Signex, at: Point, text: String) -> TextNote {
    TextNote {
        uuid: uuid::Uuid::now_v7(),
        text,
        position: at,
        rotation: 0.0,
        font_size: app
            .document_state
            .active_schematic_defaults()
            .placed_text_mm(),
        justify_h: HAlign::Left,
        justify_v: VAlign::default(),
        font_family: app.document_state.placed_font_family(),
        locked: false,
        format: Default::default(),
        rich: Default::default(),
        fill: None,
        border_color: None,
        text_color: None,
        author: None,
    }
}

fn place_text_note(app: &mut Signex, text_note: TextNote) -> bool {
    app.apply_engine_command(
        signex_engine::Command::PlaceTextNote { text_note },
        false,
        false,
    )
}
