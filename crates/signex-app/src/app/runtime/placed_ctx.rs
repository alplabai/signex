//! The Properties state of the single selected placed object (#2418): its
//! editable geometry and, when a lock holds it, the reason its rows are
//! disabled. A draft survives a refresh only while its object stays selected.
//! A text note's Text box is seeded from the note; a typed box whose note is
//! left is kept as owed to its sheet, and the update loop applies it
//! (`Signex::settle_owed_note_drafts`). Nothing here writes a document.

use super::super::*;

impl Signex {
    pub(super) fn sync_placed_panel(&mut self) {
        sync_placed_panel(self)
    }
}

fn sync_placed_panel(app: &mut Signex) {
    let selected = &app.interaction_state.active_canvas().selected;
    let selected_one = match selected.as_slice() {
        [one] => Some(*one),
        _ => None,
    };
    let (item, geometry, locked, end, note) =
        match (selected.as_slice(), app.document_state.active_engine()) {
            ([one], Some(engine)) => {
                let sheet = engine.document();
                let item = sheet.selection_unit(*one);
                let geometry = signex_engine::placed_geometry(sheet, &item);
                // The lock's own words, as a move would be refused with.
                let locked = geometry
                    .and_then(|g| {
                        signex_engine::move_to_command(
                            sheet,
                            &item,
                            g.position,
                            false,
                            Default::default(),
                        )
                    })
                    .and_then(|command| engine.lock_refusal(&command));
                let end = Signex::run_end(sheet, &item);
                let is_note = item.kind == signex_types::schematic::SelectedKind::TextNote;
                let note = (sheet.text_notes.iter())
                    .find(|n| is_note && n.uuid == item.uuid)
                    .map(|n| {
                        // A rich note's sheet written for another Typst (#3029).
                        let other = (!n.format.is_plain())
                            .then(|| sheet.other_typst_release().map(str::to_string))
                            .flatten();
                        let style = crate::panels::NoteOwnStyle {
                            fill: n.fill,
                            border_color: n.border_color,
                            text_color: n.text_color,
                            author: n.author.clone(),
                        };
                        (item, n.text.clone(), n.font_size, n.rich, other, style)
                    });
                (geometry.map(|_| item), geometry, locked, end, note)
            }
            _ => (None, None, None, None, None),
        };
    let sheet_path = app.document_state.active_path.clone();
    let run_net = match (item, sheet_path.as_deref()) {
        (Some(run), Some(sheet))
            if matches!(
                run.kind,
                signex_types::schematic::SelectedKind::Wire
                    | signex_types::schematic::SelectedKind::Bus
            ) =>
        {
            app.run_net_of(sheet, run.uuid)
        }
        _ => None,
    };
    let placed = &mut app.document_view.panel_ctx.placed;
    placed.run_net = run_net;
    if placed.draft.as_ref().is_some_and(|d| Some(d.item) != item) {
        placed.draft = None;
    }
    // A note's colour popover belongs to that note: switching to another
    // item closes it.
    if placed.item != item || note.is_none() {
        placed.note_color_picker = None;
    }
    placed.item = item;
    placed.geometry = geometry;
    placed.end = end;
    placed.locked = locked;
    placed.note_size_mm = note.as_ref().map(|(_, _, size, ..)| *size);
    placed.note_rich = note.as_ref().map(|(_, _, _, rich, ..)| *rich);
    placed.other_typst_release = note
        .as_ref()
        .and_then(|(_, _, _, _, other, _)| other.clone());
    placed.note_style = note.as_ref().map(|(.., style)| style.clone());
    let selected_note = match (&note, sheet_path.as_deref()) {
        (Some((item, text, ..)), Some(sheet)) => Some((sheet, *item, text.as_str())),
        _ => None,
    };
    placed.sync_note(selected_note);
    placed.sync_port_name(sheet_path.as_deref(), selected_one);
}
