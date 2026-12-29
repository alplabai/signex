//! A Restore and the tabs around it: an offer or a Restore still reading its
//! copy outlives a tab switch, and a refused Restore says why.

use signex_app::app::{Message, Signex};
use signex_app::autosave::{AutosaveMsg, RecoveryChoice};
use signex_app::tab_bar::TabMessage;
use std::path::{Path, PathBuf};

use super::{
    Fixture, ORIGINAL, answer, close_first_tab, complete, next_run_opens_with_a_newer_copy, notice,
    open_from_disk, sidecar_of,
};

/// The papers of the sheets as opened and of the recovery copy, in the
/// fixtures of the parent module.
const AS_OPENED: &str = "A3";
const IN_THE_COPY: &str = "A4";

/// [`next_run_opens_with_a_newer_copy`] with a second sheet open and in view.
fn with_another_sheet_in_view() -> (Fixture, Signex, PathBuf) {
    let (f, mut app, _) = next_run_opens_with_a_newer_copy();
    let other = f.doc.with_file_name("other.snxsch");
    std::fs::write(&other, ORIGINAL).unwrap();
    open_from_disk(&mut app, &other);
    assert_eq!(in_view(&app), Some(other.as_path()));
    (f, app, other)
}

fn in_view(app: &Signex) -> Option<&Path> {
    app.document_state.active_path.as_deref()
}

fn paper(app: &Signex, path: &Path) -> String {
    let engine = &app.document_state.engines[path];
    engine.document().paper_size.clone()
}

fn click_tab(app: &mut Signex, path: &Path) {
    let tabs = &app.document_state.tabs;
    let index = tabs.iter().position(|tab| tab.path == path).unwrap();
    let window_id = app.ui_state.main_window_id.expect("the main window");
    let switched = app.update(Message::Tab {
        window_id,
        msg: TabMessage::Select(index),
    });
    complete(app, switched);
    assert_eq!(in_view(app), Some(path));
}

/// The copy went into its own sheet, which is in view and unsaved; the other
/// sheet is as it was opened.
fn assert_restored(f: &Fixture, app: &Signex, other: &Path) {
    assert_eq!(paper(app, &f.doc), IN_THE_COPY);
    assert!(app.document_state.is_document_dirty(&f.doc), "unsaved");
    assert_eq!(in_view(app), Some(f.doc.as_path()));
    assert_eq!(paper(app, other), AS_OPENED, "the other sheet is untouched");
    assert!(!app.document_state.is_document_dirty(other));
    assert!(app.document_state.autosave.current_offer().is_none());
    assert!(app.document_view.error_notice.is_none());
}

#[test]
fn an_offer_outlives_tab_switches_and_restores_its_own_sheet() {
    let (f, mut app, other) = with_another_sheet_in_view();
    click_tab(&mut app, &f.doc);
    click_tab(&mut app, &other);
    let offer = app.document_state.autosave.current_offer();
    assert_eq!(offer.expect("still offered").path, f.doc);

    answer(&mut app, RecoveryChoice::Restore);

    assert_restored(&f, &app, &other);
}

#[test]
fn a_restore_still_reading_its_copy_lands_in_its_own_sheet_after_a_tab_switch() {
    let (f, mut app, other) = with_another_sheet_in_view();
    click_tab(&mut app, &f.doc);
    let restore = Message::Autosave(AutosaveMsg::Recovery(RecoveryChoice::Restore));
    let reading = app.update(restore);

    click_tab(&mut app, &other);
    assert_eq!(paper(&app, &f.doc), AS_OPENED, "the copy is not in yet");
    complete(&mut app, reading);

    assert_restored(&f, &app, &other);
}

#[test]
fn a_restore_whose_sheet_closed_meanwhile_says_so_and_keeps_the_copy() {
    let (f, mut app, _) = next_run_opens_with_a_newer_copy();
    let copy = std::fs::read(sidecar_of(&f)).unwrap();
    let restore = Message::Autosave(AutosaveMsg::Recovery(RecoveryChoice::Restore));
    let reading = app.update(restore);

    // Unedited, so the document goes with its tab.
    close_first_tab(&mut app);
    complete(&mut app, reading);

    assert_eq!(
        notice(&app),
        "autosave.snxsch was closed, so its recovery copy was not restored. The copy was kept \
         and is offered again the next time the file is opened."
    );
    assert!(app.document_state.tabs.is_empty(), "no tab comes back");
    assert_eq!(std::fs::read(sidecar_of(&f)).unwrap(), copy);
    open_from_disk(&mut app, &f.doc);
    let offer = app.document_state.autosave.current_offer();
    assert_eq!(offer.expect("offered at the next open").path, f.doc);
}
