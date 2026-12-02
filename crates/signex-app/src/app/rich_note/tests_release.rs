//! #3029: the Typst release a sheet's rich notes were written for. Properties
//! says so quietly when it is not this build's, Re-render records this
//! build's in one undo step, and a sheet that recorded none shows nothing.

use signex_types::schematic::{SelectedItem, SelectedKind, TextNoteFormat};

use super::tests::{SOURCE, note_id, rich_note, send, sheet_with};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::{Message, Signex};
use crate::panels::{NoteLayout, PanelMsg, PlacedEditMsg};

fn app_with_release(
    dir: &std::path::Path,
    format: TextNoteFormat,
    release: Option<&str>,
) -> Signex {
    let (mut app, _task) = Signex::new();
    let mut sheet = sheet_with(rich_note(SOURCE));
    sheet.text_notes[0].format = format;
    sheet.typst_release = release.map(str::to_string);
    add_sheet_with(&mut app, &dir.join("main.snxsch"), sheet);
    app.interaction_state.active_canvas_mut().selected = vec![item()];
    app.update_selection_info();
    app
}

fn item() -> SelectedItem {
    SelectedItem::new(note_id(), SelectedKind::TextNote)
}

fn shown(app: &Signex) -> Option<&str> {
    app.document_view
        .panel_ctx
        .placed
        .other_typst_release
        .as_deref()
}

fn recorded(app: &Signex) -> Option<String> {
    let engine = app.document_state.active_engine().expect("engine");
    engine.document().typst_release.clone()
}

fn rerender(app: &mut Signex) {
    let msg = PlacedEditMsg::NoteLayoutPicked {
        item: item(),
        layout: NoteLayout::Rerender,
    };
    send(
        app,
        Message::Dock(crate::dock::DockMessage::Panel(PanelMsg::PlacedEdit(msg))),
    );
}

#[test]
fn the_notice_shows_for_another_release_and_re_render_clears_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with_release(dir.path(), TextNoteFormat::Typst, Some("0.13.0"));
    assert_eq!(shown(&app), Some("0.13.0"));
    rerender(&mut app);
    let current = signex_notebook::note::TYPST_VERSION;
    assert_eq!(recorded(&app).as_deref(), Some(current));
    assert_eq!(shown(&app), None, "cleared");
    send(&mut app, Message::Edit(crate::app::EditMsg::Undo));
    assert_eq!(recorded(&app).as_deref(), Some("0.13.0"), "one undo step");
    // Undo clears the selection; selecting the note again shows the notice.
    app.interaction_state.active_canvas_mut().selected = vec![item()];
    app.update_selection_info();
    assert_eq!(shown(&app), Some("0.13.0"), "shown again");
}

#[test]
fn no_notice_without_another_release_or_a_rich_note() {
    let dir = tempfile::tempdir().expect("tempdir");
    let current = signex_notebook::note::TYPST_VERSION;
    for (format, release) in [
        (TextNoteFormat::Typst, None),
        (TextNoteFormat::Typst, Some(current)),
        (TextNoteFormat::Plain, Some("0.13.0")),
    ] {
        let app = app_with_release(dir.path(), format, release);
        assert_eq!(shown(&app), None, "{format:?} {release:?}");
    }
}
