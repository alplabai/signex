//! #3579 (N2): a close or quit that found a refused timing draft while
//! another card waited on its own choice comes back once that card is
//! answered, and asks about the draft. It never goes on and drops it, and is
//! never forgotten.

use std::path::Path;

use super::tests_draft::{
    TYPED, app_with_diagram, diagram_id, send, sheet_with_diagram, type_source,
};
use super::tests_draft_agent::{project_with_diagram, select};
use super::tests_draft_close::{holds_typed, refuse_the_draft_on};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::state::{ErrorNotice, NoticeAction};
use crate::app::{
    Message, OverlayMsg, RemoveChoice, RemoveDialogState, RemoveMsg, Signex, WindowMsg,
};
use crate::tab_bar::TabMessage;
use crate::test_scope::OwnLines;

fn has_tab(app: &Signex, sheet: &Path) -> bool {
    (app.document_state.tabs.iter()).any(|tab| tab.path.as_path() == sheet)
}

/// A File Changed on Disk card waiting on its choice, about another file.
fn disk_changed_card(app: &mut Signex, dir: &Path) {
    let mut card = ErrorNotice::new(
        signex_i18n::ids::NOTICE_DISK_CHANGED_TITLE,
        signex_i18n::ids::NOTICE_DISK_CHANGED_TITLE,
    );
    card.action = Some(NoticeAction::DiskChanged {
        path: dir.join("elsewhere.snxsch"),
        drift: crate::persist::DiskDrift::Changed,
    });
    app.document_view.error_notice = Some(card);
}

fn is_disk_card(app: &Signex) -> bool {
    (app.document_view.error_notice.as_ref())
        .is_some_and(|n| matches!(n.action, Some(NoticeAction::DiskChanged { .. })))
}

/// The held-drafts card is up, naming `sheet`.
fn asks_about(app: &Signex, sheet: &Path) {
    let notice = app.document_view.error_notice.as_ref();
    let notice = notice.expect("the held-drafts card");
    let held = matches!(notice.action, Some(NoticeAction::HeldTimingDrafts { .. }));
    assert!(held, "the held-drafts card, not another");
    let detail = notice.detail_line_en_us();
    let name = sheet.file_name().expect("a file name").to_string_lossy();
    assert!(detail.contains(&*name), "names the sheet: {detail}");
}

/// The tab close waits behind the File Changed card, and asks once that
/// card is answered.
#[test]
fn a_tab_close_waiting_behind_another_card_asks_once_it_is_answered() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &path);
    disk_changed_card(&mut app, dir.path());
    let window_id = app.ui_state.main_window_id.expect("main window");
    let msg = TabMessage::CloseClicked(app.document_state.active_tab);
    send(&mut app, Message::Tab { window_id, msg });
    assert!(is_disk_card(&app), "the other card stays");
    assert!(has_tab(&app, &path) && holds_typed(&app, &path), "it waits");
    send(&mut app, Message::Overlay(OverlayMsg::DismissErrorNotice));
    asks_about(&app, &path);
    assert!(has_tab(&app, &path), "the tab is still open");
    assert!(holds_typed(&app, &path), "the draft is intact");
}

/// A held close does not resume while a queued File Changed card waits for
/// its re-check: that card keeps its place ahead of the close (#3749 G13).
#[test]
fn a_held_close_does_not_resume_while_a_disk_card_recheck_is_pending() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &path);
    disk_changed_card(&mut app, dir.path());
    let mut queued = ErrorNotice::new(
        signex_i18n::ids::NOTICE_DISK_CHANGED_TITLE,
        signex_i18n::ids::NOTICE_DISK_CHANGED_TITLE,
    );
    queued.action = Some(NoticeAction::DiskChanged {
        path: dir.path().join("queued.snxsch"),
        drift: crate::persist::DiskDrift::Changed,
    });
    app.document_view.raise_or_queue_notice(queued);
    let window_id = app.ui_state.main_window_id.expect("main window");
    let msg = TabMessage::CloseClicked(app.document_state.active_tab);
    send(&mut app, Message::Tab { window_id, msg });
    assert!(is_disk_card(&app), "the other card stays");
    app.document_view.close_error_notice();
    assert!(
        app.document_view.disk_card_recheck.is_some(),
        "re-check due"
    );
    let _task = app.update(Message::noop());
    let up = app.document_view.error_notice.as_ref();
    let held = up.is_some_and(|n| matches!(n.action, Some(NoticeAction::HeldTimingDrafts { .. })));
    assert!(!held, "the close does not ask ahead of the queued card");
    assert!(
        !app.ui_state.timing.waiting_held.is_empty(),
        "it still waits"
    );
    assert!(has_tab(&app, &path) && holds_typed(&app, &path), "it waits");
}

/// The quit waits the same way, and asks once the other card is answered.
#[test]
fn a_quit_waiting_behind_another_card_asks_once_it_is_answered() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &path);
    disk_changed_card(&mut app, dir.path());
    send(&mut app, Message::Window(WindowMsg::CloseMainWindow));
    assert!(is_disk_card(&app), "the other card stays");
    send(&mut app, Message::Overlay(OverlayMsg::DismissErrorNotice));
    asks_about(&app, &path);
    assert!(has_tab(&app, &path), "the tab is still open");
    assert!(holds_typed(&app, &path), "the draft is intact");
}

/// Two closes wait behind the File Changed card: both come back, in
/// order, one card each; the second is not forgotten.
#[test]
fn two_waiting_closes_each_ask_in_turn() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let (a, b) = (dir.path().join("a.snxsch"), dir.path().join("b.snxsch"));
    for sheet in [&a, &b] {
        add_sheet_with(&mut app, sheet, sheet_with_diagram());
        select(&mut app, diagram_id());
        type_source(&mut app, TYPED);
        refuse_the_draft_on(&mut app, sheet);
    }
    disk_changed_card(&mut app, dir.path());
    let window_id = app.ui_state.main_window_id.expect("main window");
    for sheet in [&a, &b] {
        let tabs = &app.document_state.tabs;
        let index = tabs.iter().position(|t| &t.path == sheet).expect("tab");
        let msg = TabMessage::CloseClicked(index);
        send(&mut app, Message::Tab { window_id, msg });
        assert!(is_disk_card(&app), "the other card stays");
    }
    send(&mut app, Message::Overlay(OverlayMsg::DismissErrorNotice));
    asks_about(&app, &a);
    send(&mut app, Message::Overlay(OverlayMsg::DismissErrorNotice));
    asks_about(&app, &b);
    for sheet in [&a, &b] {
        assert!(has_tab(&app, sheet), "the tab is still open");
        assert!(holds_typed(&app, sheet), "the draft is intact");
    }
}

/// A Remove that waited behind the File Changed card, its dialog closed
/// meanwhile, is dropped from the queue and leaves everything as it was:
/// no card, the sheet listed and open, its draft still typed and refused,
/// nothing discarded or said dropped.
#[test]
fn a_waiting_remove_whose_dialog_closed_leaves_everything_untouched() {
    // A drop takes `&mut Signex`, so its line would be on this thread.
    let caught = OwnLines::begin();
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = project_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &path);
    disk_changed_card(&mut app, dir.path());
    app.ui_state.remove_dialog = Some(RemoveDialogState {
        target_path: path.clone(),
        tree_path: vec![0, 0],
        project_id: Some(app.document_state.projects[0].id),
        display_name: "main.snxsch".to_string(),
        is_outside_project: false,
        unsaved_prompt: false,
        is_directory_package: false,
        choice: None,
    });
    let confirm = RemoveMsg::Confirm(RemoveChoice::ExcludeFromProject);
    send(&mut app, Message::Remove(confirm));
    assert!(is_disk_card(&app), "the other card stays");
    assert!(app.ui_state.remove_dialog.is_some(), "the Remove waits");
    send(&mut app, Message::Remove(RemoveMsg::Close));
    assert!(app.ui_state.remove_dialog.is_none(), "the dialog closed");
    send(&mut app, Message::Overlay(OverlayMsg::DismissErrorNotice));
    assert!(app.document_view.error_notice.is_none(), "no card for it");
    let listed = (app.document_state.projects[0].data.sheets.iter())
        .any(|sheet| sheet.filename == "main.snxsch");
    assert!(listed, "the sheet is still in the project");
    assert!(has_tab(&app, &path), "its tab is open");
    let docs = &app.document_view;
    let refused = (std::iter::once(&docs.panel_ctx).chain(docs.window_panel_ctx.values()))
        .flat_map(|ctx| ctx.annotation.timing.drafts())
        .any(|d| d.sheet == path && d.text() == TYPED && d.refused);
    assert!(refused, "the draft is intact and still refused");
    let dropped = caught.said_whole(&path, "dropped unwritten");
    assert!(!dropped, "nothing was said dropped");
    assert!(
        app.ui_state.timing.waiting_held.is_empty(),
        "the queue is empty"
    );
}
