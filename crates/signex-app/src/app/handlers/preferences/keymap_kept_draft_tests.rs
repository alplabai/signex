//! A save's write that fails after the Preferences window was destroyed
//! outside the guarded paths keeps the Keyboard shortcuts draft: the next
//! open shows it, unsaved, with the not-saved banner (#3325). Discard &
//! Close still drops it.

use iced::Task;

use super::keymap_save_tests::finish_keymap_write;
use crate::app::state::{ModalId, WindowKind};
use crate::app::{Message, PreferencesMsg, Signex, WindowMsg};
use crate::config_root::isolated::IsolatedConfigRoot;
use crate::keymap::KeymapEditorModel;
use crate::preferences::{PrefMsg, PrefNav};

fn send(app: &mut Signex, msg: PrefMsg) -> Task<Message> {
    app.update(Message::Preferences(PreferencesMsg::Inner(msg)))
}

/// A booted app with Preferences open, a new custom profile on the Keyboard
/// shortcuts page, and Save pressed: the write runs.
pub(super) fn app_writing_a_keyboard_change() -> Signex {
    let (mut app, _boot) = Signex::new();
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    let _ = send(&mut app, PrefMsg::KeymapCreateCustomProfile);
    let _ = send(&mut app, PrefMsg::Save);
    assert!(
        app.ui_state.preferences_keymap_writing.is_some(),
        "fixture: the write runs"
    );
    app
}

/// The OS destroys the Preferences window: no guarded close path runs.
pub(super) fn destroy_preferences_window(app: &mut Signex) {
    let window = app
        .detached_window_of(ModalId::Preferences)
        .unwrap_or_else(|| {
            let window = iced::window::Id::unique();
            app.ui_state
                .windows
                .insert(window, WindowKind::DetachedModal(ModalId::Preferences));
            window
        });
    let _ = app.update(Message::Window(WindowMsg::SecondaryWindowClosed(window)));
    assert!(
        !app.ui_state.preferences_open,
        "fixture: Preferences closed"
    );
}

/// A folder where the file goes: the write fails.
pub(super) fn make_the_write_fail() {
    std::fs::create_dir_all(crate::keymap::config_path().unwrap()).unwrap();
}

pub(super) fn reopen(app: &mut Signex) {
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
}

pub(super) fn assert_the_kept_draft_reopens(app: &mut Signex, page: &KeymapEditorModel) {
    let live = app.ui_state.keymap_profiles.clone();
    assert_ne!(page.profile_set(), &live, "fixture: the draft differs");
    assert!(app.ui_state.preferences_pages.keymap_draft_kept);

    reopen(app);

    assert_eq!(&app.ui_state.preferences_keymap_editor, page, "draft kept");
    assert_eq!(app.ui_state.keymap_profiles, live, "live set unchanged");
    assert!(app.ui_state.preferences_dirty, "the draft is unsaved");
    assert!(
        app.ui_state
            .preferences_pages
            .dirty_pages
            .contains(&PrefNav::Keyboard),
        "the Keyboard page has the unsaved dot"
    );
    let banner = app.ui_state.preferences_pages.keymap_not_saved.as_ref();
    assert!(banner.is_some(), "the not-saved banner is up");
    assert!(
        !app.ui_state.preferences_pages.keymap_draft_kept,
        "kept for one open only"
    );
}

#[test]
fn a_window_destroyed_over_a_failed_write_reopens_the_kept_draft() {
    let _root = IsolatedConfigRoot::new();
    let mut app = app_writing_a_keyboard_change();
    let page = app.ui_state.preferences_keymap_editor.clone();

    destroy_preferences_window(&mut app);
    make_the_write_fail();
    finish_keymap_write(&mut app);

    assert_the_kept_draft_reopens(&mut app, &page);
}

/// Another page unsaved too: the destroyed window reverts the drafts, but
/// not the Keyboard shortcuts page whose write is running.
#[test]
fn a_destroyed_window_with_other_unsaved_pages_still_keeps_the_draft() {
    let _root = IsolatedConfigRoot::new();
    let mut app = app_writing_a_keyboard_change();
    let page = app.ui_state.preferences_keymap_editor.clone();
    let hover = !app.ui_state.net_hover_enabled;
    let _ = send(&mut app, PrefMsg::DraftNetHoverEnabled(hover));
    assert!(app.ui_state.preferences_dirty, "fixture: another page");

    destroy_preferences_window(&mut app);
    make_the_write_fail();
    finish_keymap_write(&mut app);

    assert_the_kept_draft_reopens(&mut app, &page);
    assert_ne!(
        app.ui_state.preferences_draft_net_hover_enabled, hover,
        "the other page was reverted"
    );
}

/// A kept draft reopened and then discarded is gone on the next open.
#[test]
fn a_kept_draft_discarded_is_not_kept_again() {
    let _root = IsolatedConfigRoot::new();
    let mut app = app_writing_a_keyboard_change();
    let page = app.ui_state.preferences_keymap_editor.clone();
    destroy_preferences_window(&mut app);
    make_the_write_fail();
    finish_keymap_write(&mut app);
    assert_the_kept_draft_reopens(&mut app, &page);

    let _ = send(&mut app, PrefMsg::DiscardAndClose);
    reopen(&mut app);

    let live = app.ui_state.keymap_profiles.clone();
    assert_eq!(app.ui_state.preferences_keymap_editor.profile_set(), &live);
    assert!(!app.ui_state.preferences_dirty);
    assert!(app.ui_state.preferences_pages.keymap_not_saved.is_none());
}

/// Discard & Close is explicit: the failed write's draft is dropped, and the
/// next open shows the live set with no banner.
#[test]
fn discard_and_close_over_a_failed_write_keeps_nothing() {
    let _root = IsolatedConfigRoot::new();
    let mut app = app_writing_a_keyboard_change();
    let live = app.ui_state.keymap_profiles.clone();

    let _ = send(&mut app, PrefMsg::DiscardAndClose);
    make_the_write_fail();
    finish_keymap_write(&mut app);

    assert!(!app.ui_state.preferences_pages.keymap_draft_kept);
    reopen(&mut app);
    assert_eq!(app.ui_state.preferences_keymap_editor.profile_set(), &live);
    assert!(!app.ui_state.preferences_dirty);
    assert!(app.ui_state.preferences_pages.keymap_not_saved.is_none());
}

/// The write lands after the window was destroyed: nothing is kept, and the
/// next open shows the saved set, clean.
#[test]
fn a_window_destroyed_over_a_landed_write_reopens_clean() {
    let _root = IsolatedConfigRoot::new();
    let mut app = app_writing_a_keyboard_change();
    let saved = app
        .ui_state
        .preferences_keymap_editor
        .clone()
        .into_profiles();

    destroy_preferences_window(&mut app);
    finish_keymap_write(&mut app);

    assert!(!app.ui_state.preferences_pages.keymap_draft_kept);
    assert_eq!(app.ui_state.keymap_profiles, saved);
    reopen(&mut app);
    assert_eq!(app.ui_state.preferences_keymap_editor.profile_set(), &saved);
    assert!(!app.ui_state.preferences_dirty);
    assert!(app.ui_state.preferences_pages.keymap_not_saved.is_none());
}
