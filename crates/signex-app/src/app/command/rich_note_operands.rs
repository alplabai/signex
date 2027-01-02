//! A rich text note's Frame and Size sections as the Properties rows set
//! them, and the close of its editor once `apply_rich_note_edit` has run
//! (#1114, mockup row 203). The ids run in the core
//! (`state/commands/properties.rs`, `note_source.rs`); the rows plan the same
//! engine command. Rules: `docs/CLI.md`, "Rich text notes".

use serde_json::Value;
use signex_types::schematic::{RichNoteLayout, SelectedItem};
use uuid::Uuid;

use super::placed_operands::PlacedRefusal;
use crate::app::Signex;
use crate::app::state::commands::properties;

impl Signex {
    /// The Frame and Size sections of the rich note `item` on the sheet an
    /// edit acts on.
    pub(crate) fn text_note_layout(&self, item: SelectedItem) -> Result<RichNoteLayout, String> {
        text_note_layout(self, item)
    }

    /// Set the Frame and Size sections of the text note `item`: one undo
    /// step.
    pub(crate) fn set_text_note_layout(
        &mut self,
        item: SelectedItem,
        layout: RichNoteLayout,
    ) -> Result<Value, PlacedRefusal> {
        set_text_note_layout(self, item, layout)
    }
}

fn text_note_layout(app: &Signex, item: SelectedItem) -> Result<RichNoteLayout, String> {
    let engine = (app.document_state.edit_engine()).ok_or("no schematic is open")?;
    properties::note_layout(engine.document(), item)
}

fn set_text_note_layout(
    app: &mut Signex,
    item: SelectedItem,
    layout: RichNoteLayout,
) -> Result<Value, PlacedRefusal> {
    app.set_text_note_props(item, properties::layout_props(layout))
}

/// Close the editor open on `note`, since its text is no longer the note's.
pub(super) fn close_note_editor(app: &mut Signex, note: Uuid) {
    let editor = &mut app.ui_state.rich_notes.editor;
    if editor.as_ref().is_some_and(|open| open.note == note) {
        *editor = None;
    }
}
