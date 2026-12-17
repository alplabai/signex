//! #3579: Cancel, and Esc on the card, leave everything as it was: the
//! project and the sheet's tab stay open and the refused draft is still
//! the person's. Save All does not count a refused draft, yet the quit
//! still asks about it.

use std::path::Path;

use super::tests_draft::{STORED, TYPED, app_with_diagram, send, stored_on, type_source};
use super::tests_draft_agent::project_with_diagram;
use super::tests_draft_answer::close_all_asked;
use super::tests_draft_close::{refuse_the_draft_on, settle};
use crate::app::{InputMsg, Message, OverlayMsg, Signex, WindowMsg};

fn has_tab(app: &Signex, sheet: &Path) -> bool {
    (app.document_state.tabs.iter()).any(|tab| tab.path.as_path() == sheet)
}

/// Some Properties still holds `TYPED` for `sheet`, marked refused.
fn holds_refused_typed(app: &Signex, sheet: &Path) -> bool {
    let docs = &app.document_view;
    std::iter::once(&docs.panel_ctx)
        .chain(docs.window_panel_ctx.values())
        .flat_map(|ctx| ctx.annotation.timing.drafts())
        .any(|d| d.sheet.as_path() == sheet && d.text() == TYPED && d.refused)
}

fn cancel(app: &mut Signex) {
    send(app, Message::Overlay(OverlayMsg::DismissErrorNotice));
}

/// (a) Cancel on Close Project's card.
#[test]
fn cancel_on_close_project_leaves_the_project_the_tab_and_the_draft() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = project_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &path);
    let task = app.close_active_project();
    settle(&mut app, task);
    assert!(app.document_view.error_notice.is_some(), "it asks");
    cancel(&mut app);
    assert!(app.document_view.error_notice.is_none(), "answered");
    assert_eq!(app.document_state.projects.len(), 1, "the project stays");
    assert!(has_tab(&app, &path), "the tab stays");
    assert!(holds_refused_typed(&app, &path), "the draft is untouched");
    assert_eq!(stored_on(&app, &path), STORED, "nothing was written");
}

/// (a) Cancel on the quit's card.
#[test]
fn cancel_on_quit_leaves_the_tab_and_the_draft() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &path);
    send(&mut app, Message::Window(WindowMsg::CloseMainWindow));
    assert!(app.document_view.error_notice.is_some(), "it asks");
    cancel(&mut app);
    assert!(app.document_view.error_notice.is_none(), "answered");
    assert!(has_tab(&app, &path), "the tab stays");
    assert!(holds_refused_typed(&app, &path), "the draft is untouched");
    assert_eq!(stored_on(&app, &path), STORED, "nothing was written");
}

/// (b) Esc on the card, through the key's own path, is Cancel.
#[test]
fn esc_on_the_card_is_cancel() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path, other) = close_all_asked(dir.path());
    let main = app.ui_state.main_window_id.expect("main window");
    let esc = InputMsg::EscapePressed { window: Some(main) };
    send(&mut app, Message::Input(esc));
    assert!(
        app.document_view.error_notice.is_none(),
        "Esc closed the card"
    );
    assert!(
        has_tab(&app, &path) && has_tab(&app, &other),
        "nothing closed"
    );
    assert!(holds_refused_typed(&app, &path), "the draft is untouched");
}

/// (c) With only a refused draft, Save All has nothing it can write, and
/// the quit still lists the draft.
#[test]
fn save_all_leaves_out_a_refused_draft_and_the_quit_still_lists_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &path);
    assert!(!app.has_typed_sheet_draft(), "Save All does not count it");
    assert!(app.unsaved_set().is_empty(), "nothing else is unsaved");
    send(&mut app, Message::Window(WindowMsg::CloseMainWindow));
    let notice = app.document_view.error_notice.as_ref();
    let detail = notice.expect("the quit asks").detail_line_en_us();
    assert!(detail.contains("main.snxsch"), "lists the draft: {detail}");
    assert!(holds_refused_typed(&app, &path), "the draft is untouched");
}
