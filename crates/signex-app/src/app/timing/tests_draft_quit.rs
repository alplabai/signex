//! #3579: a timing Source draft the sheet refused is never lost at the end
//! of a session. A quit asks first; a headless end says each one in
//! Messages. A lock lands the typed source first, and every draft a close
//! or a discard drops is said in Messages. Rules:
//! `docs/architecture/snxsch-timing-diagram.md`, "Properties".

use std::path::Path;

use signex_types::schematic::{SelectedItem, SelectedKind};

use super::tests_draft::{
    STORED, TYPED, app_with_diagram, diagram_id, send, stored_on, type_source,
};
use super::tests_draft_close::{holds_typed, refuse_the_draft_on, settle};
use crate::app::{EditMsg, Message, WindowMsg};
use crate::dock::DockMessage;
use crate::panels::PanelMsg;
use crate::test_scope::OwnLines;

/// Path 5: closing the main window is the quit request; it asks, naming
/// the sheet, and the typed source stays.
#[test]
fn quit_asks_first_while_a_timing_draft_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &path);
    send(&mut app, Message::Window(WindowMsg::CloseMainWindow));
    assert!(holds_typed(&app, &path), "the typed source is kept");
    let notice = app.document_view.error_notice.as_ref();
    let detail = notice.expect("the quit asks first").detail_line_en_us();
    assert!(detail.contains("main.snxsch"), "names the sheet: {detail}");
}

/// Path 6: a headless end says each refused draft in Messages.
#[test]
fn a_headless_end_says_each_refused_timing_draft() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &path);
    // The end is a direct call, on this thread.
    let caught = OwnLines::begin();
    let end = app.end_headless_session();
    settle(&mut app, end);
    let said = caught.said_whole(&path, "ended with the typed timing source");
    assert!(said, "said in Messages");
    assert!(holds_typed(&app, &path), "not dropped unsaid");
}

/// A lock lands the typed source first, as its own undo step, so the lock
/// never strands it as a refused draft.
#[test]
fn a_lock_lands_the_typed_source_first_as_its_own_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    let item = SelectedItem::new(diagram_id(), SelectedKind::Drawing);
    let lock = PanelMsg::ToggleItemLocked(item);
    send(&mut app, Message::Dock(DockMessage::Panel(lock)));
    let locked = app.document_state.engines[&path].item_locked(&item);
    assert_eq!(locked, Some(true), "locked");
    assert_eq!(
        stored_on(&app, &path),
        TYPED,
        "the typed source landed first"
    );
    send(&mut app, Message::Edit(EditMsg::Undo));
    assert_eq!(stored_on(&app, &path), TYPED, "the lock was its own step");
    send(&mut app, Message::Edit(EditMsg::Undo));
    assert_eq!(stored_on(&app, &path), STORED, "then the draft's");
}

/// Safe-now (a): a draft dropped with its sheet's other edits is said in
/// Messages, naming the sheet.
#[test]
fn a_dropped_timing_draft_is_said_in_messages() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    // The drop is a direct call, on this thread.
    let caught = OwnLines::begin();
    app.drop_timing_drafts_where(&|sheet: &Path| sheet == path);
    let said = caught.said_whole(&path, "dropped unwritten");
    assert!(said, "said in Messages");
}
