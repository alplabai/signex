//! #4039: a full-window surface settles what it would hide over the main
//! window's canvas. A rich note being edited is kept (applied, one undo
//! step) or closed when unchanged; one that cannot be applied keeps the
//! surface out with a notice. Under a surface no canvas overlay takes Esc,
//! so the first Esc leaves the surface.

use std::path::Path;
use std::sync::Arc;

use iced::widget::text_editor::{Action, Edit};
use signex_i18n::{Translatable, ids};
use signex_types::schematic::{
    HAlign, Point, RichNoteLayout, SchematicSheet, TextNote, TextNoteFormat, VAlign,
};

use super::tests::{FOCUS, app_with_focus, surface};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::rich_note::RichNoteMsg;
use crate::app::{EditMsg, InputMsg, Message, Signex, UiMsg};
use crate::task_driver::TaskDriver;

const SOURCE: &str = "= Layout notes\n*Keep the hot loop small.*\n";

fn note_id() -> uuid::Uuid {
    uuid::Uuid::from_u128(0x4039)
}

/// `FOCUS` installed, a sheet with one rich note in the main window.
fn app_with_a_rich_note(dir: &Path) -> Signex {
    app_with_a_note(dir, false)
}

/// [`app_with_a_rich_note`], the note locked when `locked`.
fn app_with_a_note(dir: &Path, locked: bool) -> Signex {
    let (mut app, _) = app_with_focus();
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    let note = TextNote {
        uuid: note_id(),
        text: SOURCE.into(),
        position: Point::new(100.0, 60.0),
        rotation: 0.0,
        font_size: 1.27,
        font_family: None,
        style: Default::default(),
        justify_h: HAlign::Left,
        justify_v: VAlign::Top,
        locked,
        format: TextNoteFormat::Typst,
        rich: RichNoteLayout::default(),
        fill: None,
        border_color: None,
        text_color: None,
        author: None,
    };
    let sheet = SchematicSheet {
        paper_size: "A4".into(),
        text_notes: vec![note],
        ..Default::default()
    };
    add_sheet_with(&mut app, &dir.join("main.snxsch"), sheet);
    app
}

/// Send `msg` and run every task it starts to the end.
fn send(app: &mut Signex, msg: Message) {
    let task = app.update(msg);
    TaskDriver::new()
        .settle(app, task)
        .expect("the tasks settle");
}

fn open_and_type(app: &mut Signex, typed: &str) {
    send(
        app,
        RichNoteMsg::EditorRequested {
            note: note_id(),
            at: 0,
        }
        .into(),
    );
    if !typed.is_empty() {
        let paste = Action::Edit(Edit::Paste(Arc::new(typed.to_string())));
        send(app, RichNoteMsg::EditorActed(paste).into());
    }
    assert!(app.ui_state.rich_notes.editor.is_some(), "fixture: open");
}

fn enter(app: &mut Signex) {
    let message = surface(app, FOCUS).enter_message();
    let _ = app.update(message);
}

fn press_escape(app: &mut Signex) {
    let window = app.ui_state.main_window_id;
    let _ = app.update(Message::Input(InputMsg::EscapePressed { window }));
}

fn note_text(app: &Signex) -> String {
    let engine = app.document_state.active_engine().expect("engine");
    engine.document().text_notes[0].text.clone()
}

fn can_undo(app: &Signex) -> bool {
    app.document_state
        .active_engine()
        .expect("engine")
        .can_undo()
}

/// The typed text is kept: entering the surface applies it as one undo
/// step and closes the editor; the first Esc then leaves the surface.
#[test]
fn a_rich_note_with_typed_text_is_applied_when_a_surface_comes_up() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with_a_rich_note(dir.path());
    open_and_type(&mut app, "Kept: ");

    enter(&mut app);
    assert!(app.full_window_surface().is_some(), "the surface is up");
    assert!(
        app.ui_state.rich_notes.editor.is_none(),
        "the editor closed"
    );
    assert!(note_text(&app).starts_with("Kept: "), "the typing is kept");

    press_escape(&mut app);
    assert!(app.full_window_surface().is_none(), "the first Esc leaves");
    assert!(note_text(&app).starts_with("Kept: "), "Esc dropped nothing");

    send(&mut app, Message::Edit(EditMsg::Undo));
    assert_eq!(note_text(&app), SOURCE, "one undo step");
}

/// An editor with nothing typed closes and records no undo step.
#[test]
fn an_unchanged_rich_note_editor_closes_with_no_undo_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with_a_rich_note(dir.path());
    assert!(!can_undo(&app), "fixture: a fresh sheet");
    open_and_type(&mut app, "");

    enter(&mut app);
    assert!(app.full_window_surface().is_some());
    assert!(
        app.ui_state.rich_notes.editor.is_none(),
        "the editor closed"
    );
    assert_eq!(note_text(&app), SOURCE);
    assert!(!can_undo(&app), "no undo step");
}

/// Typed text whose markup does not compile is not applied: the surface
/// stays out, the editor keeps the typing, and a notice says why.
#[test]
fn a_rich_note_that_does_not_compile_keeps_the_surface_out() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with_a_rich_note(dir.path());
    open_and_type(&mut app, "#( ");
    let editor = app.ui_state.rich_notes.editor.as_ref().expect("open");
    assert!(
        editor
            .preview
            .as_ref()
            .is_some_and(|outcome| outcome.first_error().is_some()),
        "fixture: the typed text has an error"
    );

    enter(&mut app);
    assert!(app.full_window_surface().is_none(), "not entered");
    let editor = app.ui_state.rich_notes.editor.as_ref().expect("still open");
    assert!(editor.text().starts_with("#( "), "the typing is kept");
    assert_eq!(note_text(&app), SOURCE, "nothing applied");
    assert!(!can_undo(&app));
    let shown = app.ui_state.toasts.shown();
    assert_eq!(shown.len(), 1, "one notice");
    assert_eq!(
        shown[0].text,
        Translatable::from(ids::WORKSPACE_LAYOUTS_FULL_WINDOW_NOTE_OPEN)
    );
}

/// Typed text that compiles but whose apply is refused for another reason
/// (the note is locked) keeps the surface out, and the notice carries that
/// reason, not the compile one.
#[test]
fn a_rich_note_apply_refused_otherwise_says_its_own_reason() {
    let dir = tempfile::tempdir().expect("tempdir");
    // A locked note opens no editor, so the note is locked once its editor
    // is open with typed text: the apply on entry is then refused.
    let mut app = app_with_a_note(dir.path(), false);
    open_and_type(&mut app, "Kept: ");
    assert!(
        crate::app::rich_note::typed_text_compiles(&mut app),
        "fixture: the typed text compiled"
    );
    let engine = app.document_state.active_engine_mut().expect("engine");
    let mut sheet = engine.document().clone();
    sheet.text_notes[0].locked = true;
    engine.set_document(sheet);
    let reason = app
        .document_state
        .active_engine()
        .expect("engine")
        .lock_refusal(&signex_engine::Command::UpdateText {
            target: signex_engine::TextTarget::TextNote(note_id()),
            value: String::new(),
        })
        .expect("fixture: the lock refuses the edit");

    enter(&mut app);
    assert!(app.full_window_surface().is_none(), "not entered");
    let editor = app.ui_state.rich_notes.editor.as_ref().expect("still open");
    assert!(editor.text().starts_with("Kept: "), "the typing is kept");
    assert_eq!(note_text(&app), SOURCE, "nothing applied");
    let shown = app.ui_state.toasts.shown();
    assert_eq!(shown.len(), 1, "one notice");
    assert_eq!(
        shown[0].text,
        Translatable::new(ids::WORKSPACE_LAYOUTS_FULL_WINDOW_NOTE_REFUSED).arg("why", reason)
    );
}

/// A picker opened while a surface is up (from a shortcut, say) is not
/// drawn and does not take Esc: the first Esc leaves the surface.
#[test]
fn a_picker_under_a_surface_does_not_take_escape() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with_a_rich_note(dir.path());
    app.interaction_state.zoom_presets_open = true;
    assert_eq!(
        format!("{:?}", app.escape_overlay_message()),
        format!("{:?}", Some(Message::Ui(UiMsg::ZoomPresetsDismissed))),
        "control: on the sheet the presets take Esc"
    );

    enter(&mut app);
    assert!(
        !app.interaction_state.zoom_presets_open,
        "entering closes the presets"
    );
    app.interaction_state.zoom_presets_open = true;
    assert!(
        app.escape_overlay_message().is_none(),
        "hidden under the surface, it claims no Esc"
    );
    press_escape(&mut app);
    assert!(app.full_window_surface().is_none(), "the first Esc leaves");
}

/// A one-line edit of the note's text on `sheet`, `typed` so far.
fn one_line_edit(sheet: &Path, typed: &str) -> crate::app::TextEditState {
    crate::app::TextEditState {
        uuid: note_id(),
        kind: signex_types::schematic::SelectedKind::TextNote,
        text: typed.into(),
        original_text: SOURCE.into(),
        world_x: 100.0,
        world_y: 60.0,
        sheet: Some(sheet.to_path_buf()),
        placement: None,
    }
}

/// Open a blank sheet in `dir` and bring it into view.
fn open_another_sheet(app: &mut Signex, dir: &Path) {
    let blank = SchematicSheet {
        paper_size: "A4".into(),
        ..Default::default()
    };
    add_sheet_with(app, &dir.join("other.snxsch"), blank);
}

/// The note's text on the sheet at `path`, in view or not.
fn note_text_at(app: &Signex, path: &Path) -> String {
    let engine = &app.document_state.engines[path];
    engine.document().text_notes[0].text.clone()
}

/// The main window's one-line text edit commits as the surface comes up, as
/// a click elsewhere does; the first Esc then leaves the surface.
#[test]
fn the_main_windows_one_line_edit_commits_when_a_surface_comes_up() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with_a_rich_note(dir.path());
    let sheet = dir.path().join("main.snxsch");
    app.interaction_state.editing_text = Some(one_line_edit(&sheet, "Plain"));

    enter(&mut app);
    assert!(app.full_window_surface().is_some(), "the surface is up");
    assert!(app.interaction_state.editing_text.is_none(), "it closed");
    assert_eq!(note_text(&app), "Plain", "the typing is kept");

    press_escape(&mut app);
    assert!(app.full_window_surface().is_none(), "the first Esc leaves");
    send(&mut app, Message::Edit(EditMsg::Undo));
    assert_eq!(note_text(&app), SOURCE, "one undo step");
}

/// A one-line edit in an undocked window is not covered by the surface: it
/// stays open with its typing, and the sheet is not written.
#[test]
fn an_undocked_windows_one_line_edit_stays_open() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with_a_rich_note(dir.path());
    let undocked = dir.path().join("main.snxsch");
    // Another sheet in the main window; the note's sheet in its own window.
    open_another_sheet(&mut app, dir.path());
    let window = iced::window::Id::unique();
    app.ui_state.windows.insert(
        window,
        crate::app::WindowKind::UndockedTab {
            path: undocked.clone(),
            title: "main".into(),
        },
    );
    (app.interaction_state.canvases).insert(window, crate::canvas::CanvasSlot::new());
    app.interaction_state.editing_text = Some(one_line_edit(&undocked, "Plain"));
    assert_eq!(
        app.text_edit_undocked_window(),
        Some(window),
        "fixture: the edit is in the undocked window"
    );

    enter(&mut app);
    assert!(app.full_window_surface().is_some(), "the surface is up");
    let open = app.interaction_state.editing_text.as_ref();
    assert_eq!(open.map(|edit| edit.text.as_str()), Some("Plain"), "open");
    assert_eq!(note_text_at(&app, &undocked), SOURCE, "nothing written");
}

/// Typed rich-note text whose compile has not come back yet cannot be
/// applied as it stands: the surface stays out, the editor keeps the typing.
#[test]
fn a_rich_note_whose_compile_has_not_come_back_keeps_the_surface_out() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with_a_rich_note(dir.path());
    open_and_type(&mut app, "");
    // Typed, and the compile it starts is never run.
    let paste = Action::Edit(Edit::Paste(Arc::new("Late: ".to_string())));
    let _pending = app.update(RichNoteMsg::EditorActed(paste).into());
    assert!(
        !crate::app::rich_note::typed_text_compiles(&mut app),
        "fixture: no compile of the typed text yet"
    );

    enter(&mut app);
    assert!(app.full_window_surface().is_none(), "not entered");
    let editor = app.ui_state.rich_notes.editor.as_ref().expect("still open");
    assert!(editor.text().starts_with("Late: "), "the typing is kept");
    assert_eq!(note_text(&app), SOURCE, "nothing applied");
    let shown = app.ui_state.toasts.shown();
    assert_eq!(shown.len(), 1, "one notice");
    assert_eq!(
        shown[0].text,
        Translatable::from(ids::WORKSPACE_LAYOUTS_FULL_WINDOW_NOTE_OPEN)
    );
}

/// A rich note editor on a sheet not in view is not shown, so the surface
/// leaves it as it is: open, its typing kept, nothing applied.
#[test]
fn a_rich_note_editor_on_a_sheet_not_in_view_is_left_alone() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with_a_rich_note(dir.path());
    let sheet = dir.path().join("main.snxsch");
    open_and_type(&mut app, "Elsewhere: ");
    open_another_sheet(&mut app, dir.path());
    assert_ne!(
        app.document_state.active_path.as_deref(),
        Some(sheet.as_path()),
        "fixture: another sheet in view"
    );

    enter(&mut app);
    assert!(app.full_window_surface().is_some(), "the surface is up");
    let editor = app.ui_state.rich_notes.editor.as_ref().expect("still open");
    assert!(
        editor.text().starts_with("Elsewhere: "),
        "the typing is kept"
    );
    assert_eq!(note_text_at(&app, &sheet), SOURCE, "nothing applied");
}
