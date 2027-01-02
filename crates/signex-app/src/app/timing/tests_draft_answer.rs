//! #3579: the answers to the card a close or quit opens over a timing
//! Source draft its sheet refused. Keep open leaves those sheets open and
//! closes the rest; Discard draft drops the draft, says so in Messages and
//! goes on; Cancel closes nothing. A headless end reports each draft for
//! the run's exit status.

use std::path::{Path, PathBuf};

use super::tests_draft::{TYPED, app_with_diagram, send, type_source};
use super::tests_draft_agent::{empty_sheet, project_with_diagram};
use super::tests_draft_close::{holds_typed, refuse_the_draft_on, settle};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::{Message, OverlayMsg, Signex, TabContextAction, UiMsg, WindowMsg};
use crate::test_scope::OwnLines;

fn has_tab(app: &Signex, sheet: &Path) -> bool {
    (app.document_state.tabs.iter()).any(|tab| tab.path.as_path() == sheet)
}

/// `main.snxsch` with a refused draft and `other.snxsch` open, and Close
/// All asked about the draft.
pub(super) fn close_all_asked(dir: &Path) -> (Signex, PathBuf, PathBuf) {
    let (mut app, path) = app_with_diagram(dir);
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &path);
    let other = dir.join("other.snxsch");
    add_sheet_with(&mut app, &other, empty_sheet());
    send(&mut app, Message::Ui(UiMsg::Noop));
    let task = app.handle_tab_context_action(TabContextAction::CloseAll);
    settle(&mut app, task);
    assert!(app.document_view.error_notice.is_some(), "it asks");
    (app, path, other)
}

#[test]
fn keep_open_leaves_the_held_sheet_open_and_closes_the_rest() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path, other) = close_all_asked(dir.path());
    send(
        &mut app,
        Message::Overlay(OverlayMsg::TimingDraftKeepOpenChosen),
    );
    assert!(has_tab(&app, &path), "the held sheet stays open");
    assert!(holds_typed(&app, &path), "with its draft");
    assert!(!has_tab(&app, &other), "the other tab closed");
    assert!(app.document_view.error_notice.is_none(), "answered");
}

#[test]
fn discard_draft_drops_it_says_so_and_closes_every_tab() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path, other) = close_all_asked(dir.path());
    // The answer is handled in `update`, on this thread.
    let caught = OwnLines::begin();
    send(
        &mut app,
        Message::Overlay(OverlayMsg::TimingDraftDiscardChosen),
    );
    let said = caught.said_whole(&path, "dropped unwritten");
    assert!(said, "the drop is said in Messages");
    assert!(
        !has_tab(&app, &path) && !has_tab(&app, &other),
        "all closed"
    );
    assert!(
        !holds_typed(&app, &path),
        "the draft was discarded, as asked"
    );
}

#[test]
fn cancel_closes_nothing_and_keeps_the_draft() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path, other) = close_all_asked(dir.path());
    send(&mut app, Message::Overlay(OverlayMsg::DismissErrorNotice));
    assert!(
        has_tab(&app, &path) && has_tab(&app, &other),
        "nothing closed"
    );
    assert!(holds_typed(&app, &path), "the draft stays");
}

/// Close Project's card offers Discard draft, which closes the project.
#[test]
fn discard_draft_on_close_project_closes_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = project_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &path);
    let task = app.close_active_project();
    settle(&mut app, task);
    send(
        &mut app,
        Message::Overlay(OverlayMsg::TimingDraftDiscardChosen),
    );
    assert!(
        !holds_typed(&app, &path),
        "the draft was discarded, as asked"
    );
    assert!(app.document_state.projects.is_empty(), "the project closed");
}

/// The quit's card: Discard draft drops it, and the quit goes on.
#[test]
fn discard_draft_on_quit_drops_it_and_quits() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &path);
    send(&mut app, Message::Window(WindowMsg::CloseMainWindow));
    assert!(app.document_view.error_notice.is_some(), "it asks");
    let msg = Message::Overlay(OverlayMsg::TimingDraftDiscardChosen);
    let task = app.update(msg);
    let mut driver = crate::task_driver::TaskDriver::new();
    driver.settle(&mut app, task).expect("the quit settles");
    assert!(
        !holds_typed(&app, &path),
        "the draft was discarded, as asked"
    );
    assert!(
        app.document_view.error_notice.is_none(),
        "it no longer asks"
    );
    // The main window closed, which ends the app: the quit went on.
    assert!(driver.has_exited(), "the quit went on");
}

/// T4: a headless end reports the draft, so the CLI exits 1.
#[test]
fn a_headless_end_reports_each_unwritten_timing_draft() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &path);
    let end = app.end_headless_session();
    settle(&mut app, end);
    let lines = app.unwritten_timing_draft_lines();
    assert_eq!(lines.len(), 1, "{lines:?}");
    let name = path.display().to_string();
    let line = lines[0].replace(['\u{2068}', '\u{2069}'], "");
    assert!(line.contains(&name), "{line}");
}
