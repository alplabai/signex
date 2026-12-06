//! #3579 (N2): a close or quit that found a refused timing draft while
//! another card waited on its own choice comes back once that card is
//! answered, and asks about the draft. It never goes on and drops it, and is
//! never forgotten.

use std::path::Path;

use super::tests_draft::{
    TYPED, app_with_diagram, diagram_id, send, sheet_with_diagram, type_source,
};
use super::tests_draft_agent::select;
use super::tests_draft_close::{holds_typed, refuse_the_draft_on};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::state::{ErrorNotice, NoticeAction};
use crate::app::{Message, OverlayMsg, Signex, WindowMsg};
use crate::tab_bar::TabMessage;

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
