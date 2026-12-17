//! A keyboard shortcuts draft kept from a failed write (#3325) is unsaved
//! work on quit: the Exit confirm lists it, Discard All drops it, and Cancel
//! keeps it with the app open.

use iced::Task;

use super::keymap_kept_draft_tests::{
    app_writing_a_keyboard_change, assert_the_kept_draft_reopens, destroy_preferences_window,
    make_the_write_fail, reopen,
};
use super::keymap_save_tests::finish_keymap_write;
use crate::app::{Message, ProjectCloseChoice, ProjectMsg, Signex, WindowMsg};
use crate::config_root::isolated::IsolatedConfigRoot;
use crate::keymap::KeymapEditorModel;

/// An app whose Preferences window was destroyed while a keyboard shortcuts
/// write ran, and the write failed: the draft is kept. Returns it.
fn app_with_a_kept_draft() -> (Signex, KeymapEditorModel) {
    let mut app = app_writing_a_keyboard_change();
    let page = app.ui_state.preferences_keymap_editor.clone();
    destroy_preferences_window(&mut app);
    make_the_write_fail();
    finish_keymap_write(&mut app);
    assert!(app.has_kept_keymap_draft(), "fixture: the draft is kept");
    (app, page)
}

fn quit(app: &mut Signex) -> Task<Message> {
    app.update(Message::Window(WindowMsg::QuitRequested))
}

fn choose(app: &mut Signex, choice: ProjectCloseChoice) -> Task<Message> {
    app.update(Message::Project(ProjectMsg::AppQuitConfirm(choice)))
}

#[test]
fn quitting_with_a_kept_draft_asks_first() {
    let _root = IsolatedConfigRoot::new();
    let (mut app, _page) = app_with_a_kept_draft();

    let _ = quit(&mut app);

    let confirm = app.ui_state.app_quit_confirm.as_ref();
    let confirm = confirm.expect("the Exit confirm is up");
    assert!(confirm.keymap_draft, "the kept draft is listed");
    assert!(confirm.dirty_paths.is_empty() && confirm.dirty_rows.is_empty());
    assert!(app.has_kept_keymap_draft(), "nothing dropped yet");
}

/// The write landed: nothing is kept, and the quit does not ask.
#[test]
fn quitting_without_a_kept_draft_does_not_ask() {
    let _root = IsolatedConfigRoot::new();
    let mut app = app_writing_a_keyboard_change();
    destroy_preferences_window(&mut app);
    finish_keymap_write(&mut app);
    assert!(!app.has_kept_keymap_draft(), "fixture: nothing kept");

    let task = quit(&mut app);

    assert!(app.ui_state.app_quit_confirm.is_none(), "no Exit confirm");
    assert_ne!(task.units(), 0, "the main window is closed");
}

#[test]
fn discard_all_drops_the_kept_draft() {
    let _root = IsolatedConfigRoot::new();
    let (mut app, _page) = app_with_a_kept_draft();
    let live = app.ui_state.keymap_profiles.clone();
    let _ = quit(&mut app);

    let _ = choose(&mut app, ProjectCloseChoice::DiscardAll);

    assert!(app.ui_state.app_quit_confirm.is_none());
    assert!(!app.has_kept_keymap_draft(), "the draft is dropped");
    assert_eq!(app.ui_state.keymap_profiles, live, "live set unchanged");
    reopen(&mut app);
    assert_eq!(app.ui_state.preferences_keymap_editor.profile_set(), &live);
    assert!(!app.ui_state.preferences_dirty);
    assert!(app.ui_state.preferences_pages.keymap_not_saved.is_none());
}

#[test]
fn cancel_keeps_the_app_open_and_the_draft() {
    let _root = IsolatedConfigRoot::new();
    let (mut app, page) = app_with_a_kept_draft();
    let _ = quit(&mut app);

    let answer = choose(&mut app, ProjectCloseChoice::Cancel);

    assert!(app.ui_state.app_quit_confirm.is_none());
    crate::task_driver::assert_quit_declined(answer);
    assert_the_kept_draft_reopens(&mut app, &page);
}

/// A draft kept behind an open Exit confirm that did not list it is not
/// dropped by Discard All: the confirm is listed again with it.
#[test]
fn a_draft_kept_behind_the_confirm_is_listed_before_discard() {
    let _root = IsolatedConfigRoot::new();
    let (mut app, _page) = app_with_a_kept_draft();
    let _ = quit(&mut app);
    if let Some(confirm) = app.ui_state.app_quit_confirm.as_mut() {
        confirm.keymap_draft = false;
    }

    let _ = choose(&mut app, ProjectCloseChoice::DiscardAll);

    let confirm = app.ui_state.app_quit_confirm.as_ref();
    assert!(confirm.is_some_and(|c| c.keymap_draft), "listed again");
    assert!(app.ui_state.quit_confirm_refreshed);
    assert!(app.has_kept_keymap_draft(), "nothing dropped");
}
