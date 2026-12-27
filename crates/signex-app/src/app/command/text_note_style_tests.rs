//! #4368: a text note's own colours and author, edited from Properties. Each
//! pick (through `Signex::update`) is one undo step, Default sends the
//! theme's colour back, and a typed Author commits on Enter.

use std::path::Path;

use signex_types::schematic::{
    HAlign, Point, SchematicSheet, SelectedItem, SelectedKind, TextNote, TextNoteFormat, VAlign,
};
use signex_types::theme::Color;
use uuid::Uuid;

use crate::app::Signex;
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::panels::{NoteColorSlot, PanelMsg, PlacedEditMsg, PlacedField};

fn note_id() -> Uuid {
    Uuid::from_u128(4368)
}

fn sheet() -> SchematicSheet {
    SchematicSheet {
        paper_size: "A4".into(),
        text_notes: vec![TextNote {
            uuid: note_id(),
            text: "check the pull-up".into(),
            position: Point::new(150.0, 10.0),
            rotation: 0.0,
            font_size: 1.27,
            font_family: None,
            justify_h: HAlign::Left,
            justify_v: VAlign::Top,
            locked: false,
            format: TextNoteFormat::Plain,
            rich: Default::default(),
            fill: None,
            border_color: None,
            text_color: None,
            author: None,
        }],
        ..Default::default()
    }
}

fn app_with(dir: &Path) -> Signex {
    let (mut app, _task) = Signex::new();
    add_sheet_with(&mut app, &dir.join("main.snxsch"), sheet());
    app.interaction_state.active_canvas_mut().selected = vec![item()];
    app.update_selection_info();
    app
}

fn note(app: &Signex) -> &TextNote {
    &app.document_state
        .active_engine()
        .expect("engine")
        .document()
        .text_notes[0]
}

fn item() -> SelectedItem {
    SelectedItem::new(note_id(), SelectedKind::TextNote)
}

fn send(app: &mut Signex, msg: PlacedEditMsg) {
    let _ = app.update(crate::app::Message::Dock(crate::dock::DockMessage::Panel(
        PanelMsg::PlacedEdit(msg),
    )));
}

fn pick(app: &mut Signex, slot: NoteColorSlot, color: Option<Color>) {
    send(
        app,
        PlacedEditMsg::NoteLayoutPicked {
            item: item(),
            layout: slot.pick(color),
        },
    );
}

fn undo(app: &mut Signex) {
    let _ = app.update(crate::app::Message::Edit(crate::app::EditMsg::Undo));
}

/// Each colour pick changes only its own field, and one undo restores it.
#[test]
fn a_colour_pick_is_one_undo_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path());
    let red = Color::new(255, 0, 0, 255);
    for slot in [
        NoteColorSlot::Fill,
        NoteColorSlot::Border,
        NoteColorSlot::Text,
    ] {
        pick(&mut app, slot, Some(red));
        let own = (
            note(&app).fill,
            note(&app).border_color,
            note(&app).text_color,
        );
        let expected = match slot {
            NoteColorSlot::Fill => (Some(red), None, None),
            NoteColorSlot::Border => (None, Some(red), None),
            NoteColorSlot::Text => (None, None, Some(red)),
        };
        assert_eq!(own, expected);
        undo(&mut app);
        let own = (
            note(&app).fill,
            note(&app).border_color,
            note(&app).text_color,
        );
        assert_eq!(own, (None, None, None), "one undo restores {slot:?}");
    }
}

/// Reset to Default sends a colour back to the theme's, also one step.
#[test]
fn default_sends_the_colour_back_to_the_theme() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path());
    let green = Color::new(0, 255, 0, 255);
    pick(&mut app, NoteColorSlot::Fill, Some(green));
    pick(&mut app, NoteColorSlot::Fill, None);
    assert_eq!(note(&app).fill, None);
    undo(&mut app);
    assert_eq!(note(&app).fill, Some(green), "the reset was one step");
}

/// A typed Author commits on Enter, one undo step; a blank one clears it.
#[test]
fn a_typed_author_commits_on_enter_and_a_blank_one_clears_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path());
    send(
        &mut app,
        PlacedEditMsg::Typed {
            item: item(),
            field: PlacedField::NoteAuthor,
            text: "A. Writer".into(),
        },
    );
    assert_eq!(note(&app).author, None, "typing alone changes nothing");
    send(
        &mut app,
        PlacedEditMsg::Submitted {
            item: item(),
            field: PlacedField::NoteAuthor,
        },
    );
    assert_eq!(note(&app).author.as_deref(), Some("A. Writer"));
    send(
        &mut app,
        PlacedEditMsg::Typed {
            item: item(),
            field: PlacedField::NoteAuthor,
            text: "  ".into(),
        },
    );
    send(
        &mut app,
        PlacedEditMsg::Submitted {
            item: item(),
            field: PlacedField::NoteAuthor,
        },
    );
    assert_eq!(note(&app).author, None);
    undo(&mut app);
    assert_eq!(note(&app).author.as_deref(), Some("A. Writer"));
    undo(&mut app);
    assert_eq!(note(&app).author, None);
}
