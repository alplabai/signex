//! #3194: an agent's edit arrives while the person is still typing a drawing
//! value in Properties (a preview in the engine). The person's value must be
//! settled as its own step first, never folded into the agent's or left out
//! of the history.

use serde_json::{Value, json};
use signex_types::schematic::{FillType, Point, SchDrawing, SelectedItem, SelectedKind};

use super::super::Input;
use super::{app_in, ask_with_task, call, line};
use crate::app::{EditMsg, Message, Signex};
use crate::dock::DockMessage;
use crate::panels::{DrawingFieldId as F, PanelMsg};

fn width(app: &Signex, sheet: &std::path::Path) -> f64 {
    let drawings = &app.document_state.engines[sheet].document().drawings;
    match drawings.last().expect("the rectangle") {
        SchDrawing::Rect { start, end, .. } => (end.x - start.x).abs(),
        other => panic!("not a rectangle: {other:?}"),
    }
}

/// The fixture with a saved rectangle of width 20 on `b`, selected, and "45"
/// typed into its Width box without leaving it.
fn typing_on_b(dir: &std::path::Path) -> (Signex, std::path::PathBuf) {
    let mut app = app_in(dir);
    let b = dir.join("b.snxsch");
    let rect = SchDrawing::Rect {
        uuid: uuid::Uuid::now_v7(),
        start: Point::new(10.0, 10.0),
        end: Point::new(30.0, 20.0),
        width: 0.2,
        fill: FillType::None,
        stroke_color: None,
        locked: false,
    };
    let id = rect.uuid();
    let engine = app.document_state.engines.get_mut(&b).expect("b");
    engine
        .execute(signex_engine::Command::PlaceSchDrawing { drawing: rect })
        .expect("placed");
    engine.mark_saved();
    app.document_state.mark_document_clean(&b);
    let canvas = app.interaction_state.active_canvas_mut();
    canvas.selected = vec![SelectedItem::new(id, SelectedKind::Drawing)];
    app.update_selection_info();
    let typed = PanelMsg::DrawingFieldTyping(F::RectWidth, "45".into());
    let _ = app.update(Message::Dock(DockMessage::Panel(typed)));
    assert_eq!(width(&app, &b), 45.0, "the preview is shown");
    assert!(app.document_state.engines[&b].live_edit_drawing().is_some());
    assert!(!app.document_state.is_document_dirty(&b));
    (app, b)
}

#[test]
fn an_agent_edit_mid_typing_lands_the_persons_value_as_its_own_step_first() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, b) = typing_on_b(dir.path());
    let started = app.document_state.engines[&b].revision();
    let edits = json!([{"id": "place_junction", "args": {"at": [20, 20]}}]);
    let doc = b.display().to_string();
    let applied = call(
        &mut app,
        "apply_edits",
        json!({"document": doc, "expect_revision": started, "edits": edits}),
    );
    assert_eq!(applied["status"], "answered", "{applied}");

    let engine = &app.document_state.engines[&b];
    assert_eq!(engine.live_edit_drawing(), None, "the core settled it");
    assert!(app.document_view.live_drawing_edit.is_none());
    assert!(app.document_state.is_document_dirty(&b));
    assert_eq!(width(&app, &b), 45.0);
    let junctions = engine.document().junctions.len();
    assert!(junctions > 0, "the agent's junction landed");

    // The person's undo: the agent's step first, then their own typed value.
    let _ = app.update(Message::Edit(EditMsg::Undo));
    let left = app.document_state.engines[&b].document().junctions.len();
    assert_eq!(left, junctions - 1, "the agent's step went first");
    assert_eq!(width(&app, &b), 45.0, "the typed value is its own step");
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(width(&app, &b), 30.0 - 10.0);
}

/// Send the agent's `save_document` for `sheet`: what the app holds once the
/// request ran (the bytes are encoded by then) and the write still to run.
fn agent_save(app: &mut Signex, sheet: &std::path::Path) -> iced::Task<Message> {
    let args = json!({"document": sheet.display().to_string()});
    let request = line(app, "save_document", args);
    let (saved, task) = ask_with_task(app, Input::Line(request));
    assert_eq!(saved["status"], "ran", "{saved}");
    task
}

/// Run the save's write to its end and read the rectangle's width back.
fn written_width(app: &mut Signex, sheet: &std::path::Path, task: iced::Task<Message>) -> f64 {
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the save settled");
    let text = std::fs::read_to_string(sheet).expect("the sheet was written");
    let file = signex_types::format::SnxSchematic::parse(&text).expect("reopens");
    match file.sheet.drawings.last().expect("the rectangle") {
        SchDrawing::Rect { start, end, .. } => (end.x - start.x).abs(),
        other => panic!("not a rectangle: {other:?}"),
    }
}

/// #3231: an agent's `save_document` while the person types settles the
/// preview as the GUI's Save does, before the sheet is encoded: the typed
/// value is one undo step by the time the request has run, then written.
#[test]
fn an_agent_save_mid_typing_settles_the_preview_before_it_writes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, b) = typing_on_b(dir.path());
    let task = agent_save(&mut app, &b);
    // The write has not run yet: the commit cannot be the saved mark's.
    assert_eq!(app.document_state.engines[&b].live_edit_drawing(), None);
    assert!(app.document_view.live_drawing_edit.is_none());
    assert!(app.document_state.is_document_dirty(&b), "committed first");

    assert_eq!(written_width(&mut app, &b, task), 45.0);
    assert!(!app.document_state.is_document_dirty(&b), "saved");
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(width(&app, &b), 20.0, "an undo step covers the typed value");
}

/// #3231: text the box cannot store was never a value. The agent's save puts
/// the last valid preview back and writes the value from before the edit, so
/// the clean point is never on the preview.
#[test]
fn an_agent_save_on_a_typo_writes_the_value_from_before_the_edit() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, b) = typing_on_b(dir.path());
    let typo = PanelMsg::DrawingFieldTyping(F::RectWidth, "45x".into());
    let _ = app.update(Message::Dock(DockMessage::Panel(typo)));
    assert_eq!(
        width(&app, &b),
        45.0,
        "the engine keeps the last valid preview"
    );
    let task = agent_save(&mut app, &b);
    assert_eq!(app.document_state.engines[&b].live_edit_drawing(), None);
    assert_eq!(width(&app, &b), 20.0, "put back before the encode");

    assert_eq!(written_width(&mut app, &b, task), 20.0);
    assert!(!app.document_state.is_document_dirty(&b));
    assert_eq!(width(&app, &b), 20.0, "no clean point on the preview");
}

/// The request is refused and the person's typing is left as it was: the
/// preview still open, the sheet clean, nothing written.
fn refused_leaving_the_preview(app: &mut Signex, b: &std::path::Path, id: &str, args: Value) {
    let before = std::fs::read_to_string(b).ok();
    let reply = call(app, id, args);
    assert_eq!(reply["status"], "refused", "{reply}");
    assert!(app.document_state.engines[b].live_edit_drawing().is_some());
    assert!(app.document_view.live_drawing_edit.is_some());
    assert_eq!(width(app, b), 45.0);
    assert!(!app.document_state.is_document_dirty(b));
    assert_eq!(std::fs::read_to_string(b).ok(), before, "nothing written");
}

/// #3231: an agent's Save As never reaches the sheet; the channel refuses a
/// command that writes a path it names, so the preview is not settled.
#[test]
fn an_agent_save_as_mid_typing_is_refused_and_the_typing_stays() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, b) = typing_on_b(dir.path());
    let to = dir.path().join("copy.snxsch").display().to_string();
    let args = json!({"document": b.display().to_string(), "path": to});
    refused_leaving_the_preview(&mut app, &b, "save_document_as", args);
    assert!(!dir.path().join("copy.snxsch").exists());
}

/// #3231, today's behaviour pinned: the person types on their active sheet,
/// and an agent's close of that sheet is refused, so the typing is not lost.
#[test]
fn an_agent_close_of_the_sheet_being_typed_on_is_refused_and_the_typing_stays() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, b) = typing_on_b(dir.path());
    let args = json!({"document": b.display().to_string()});
    refused_leaving_the_preview(&mut app, &b, "close_active_document", args);
    assert!(app.document_state.tabs.iter().any(|t| t.path == b));
}

/// #3320: a sheet renamed while a drawing value is typed on it takes the open
/// edit along, so leaving the box lands the value on the renamed sheet.
#[test]
fn a_rename_mid_typing_takes_the_drawing_edit_along() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, b) = typing_on_b(dir.path());
    let moved = dir.path().join("moved.snxsch");
    app.rekey_document(&b, &moved);
    let live = app.document_view.live_drawing_edit.as_ref();
    assert_eq!(live.map(|l| l.path.clone()), Some(moved.clone()));
    assert!(!app.commit_live_drawing_edit(), "the value reads and lands");
    assert_eq!(app.document_state.engines[&moved].live_edit_drawing(), None);
    assert!(app.document_view.live_drawing_edit.is_none());
    assert!(app.document_state.is_document_dirty(&moved));
    assert_eq!(width(&app, &moved), 45.0);
}
