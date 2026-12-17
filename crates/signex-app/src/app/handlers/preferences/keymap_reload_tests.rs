//! Reload from disk on the Keyboard shortcuts page (#3325): the file is read
//! in a task, the page's edits are dropped only once the person confirmed
//! (or when there were none), and a read that fails keeps them.

use iced::Task;

use crate::app::{Message, PreferencesMsg, Signex};
use crate::config_root::isolated::IsolatedConfigRoot;
use crate::keymap::{KeymapEditorModel, ShortcutProfileSet};
use crate::preferences::{KeymapReloadMsg, KeymapReloadState, PrefMsg};

fn send(app: &mut Signex, msg: KeymapReloadMsg) -> Task<Message> {
    app.update(Message::Preferences(PreferencesMsg::Inner(
        PrefMsg::KeymapReload(msg),
    )))
}

/// Run `task` as the runtime would, its messages handed back to the app.
fn settle(app: &mut Signex, task: Task<Message>) {
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the reload task settles");
}

/// Run the read `task` now and keep its result, so a test decides when the
/// result lands.
fn read_now(task: Task<Message>) -> Vec<Message> {
    let read = crate::task_driver::TaskDriver::new()
        .outputs(task)
        .expect("the read runs");
    assert_eq!(read.len(), 1, "fixture: the read reports once");
    read
}

/// Hand a result kept by [`read_now`] to the app, as the runtime would.
fn land(app: &mut Signex, read: Vec<Message>) -> Task<Message> {
    let mut follow_up = Task::none();
    for message in read {
        follow_up = app.update(message);
    }
    follow_up
}

fn has_profile(set: &ShortcutProfileSet, id: &str) -> bool {
    set.profiles().any(|profile| profile.id == id)
}

/// The custom profile the page creates first.
const CREATED: &str = "custom-1";
/// The custom profile another program wrote to the file.
const ON_DISK: &str = "disk";

/// A booted app with Preferences open on an unedited page.
fn open_app() -> Signex {
    let (mut app, _boot) = Signex::new();
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    assert!(
        !app.ui_state.preferences_dirty,
        "fixture: the page is clean"
    );
    app
}

/// The same, with a new custom profile on the page, not saved yet.
fn app_with_a_keyboard_change() -> Signex {
    let mut app = open_app();
    let _ = app.update(Message::Preferences(PreferencesMsg::Inner(
        PrefMsg::KeymapCreateCustomProfile,
    )));
    assert!(app.ui_state.preferences_dirty, "fixture: the page changed");
    app
}

/// Another program writes a set with an extra custom profile to the file.
fn write_file_elsewhere(app: &Signex) -> ShortcutProfileSet {
    let mut other = KeymapEditorModel::new(app.ui_state.keymap_profiles.clone());
    other.create_custom_from_active(ON_DISK, "Disk").unwrap();
    let set = other.into_profiles();
    let path = crate::keymap::config_path().unwrap();
    crate::keymap::save_profile_set_at(&path, &set).unwrap();
    set
}

fn page_has(app: &Signex, id: &str) -> bool {
    has_profile(app.ui_state.preferences_keymap_editor.profile_set(), id)
}

#[test]
fn a_reload_without_edits_reads_the_file_at_once_and_resets_the_page() {
    let _root = IsolatedConfigRoot::new();
    let mut app = open_app();
    let on_disk = write_file_elsewhere(&app);

    let task = send(&mut app, KeymapReloadMsg::Requested);
    assert!(
        matches!(
            app.ui_state.preferences_pages.keymap_reload,
            KeymapReloadState::Reading { .. }
        ),
        "no question is asked"
    );
    assert!(
        !has_profile(&app.ui_state.keymap_profiles, ON_DISK),
        "update reads nothing inline"
    );
    settle(&mut app, task);

    assert_eq!(app.ui_state.keymap_profiles, on_disk);
    assert_eq!(
        app.ui_state.preferences_keymap_editor.profile_set(),
        &on_disk
    );
    assert!(!app.ui_state.preferences_dirty);
    assert_eq!(
        app.ui_state.preferences_pages.keymap_reload,
        KeymapReloadState::Idle
    );
    assert!(app.ui_state.preferences_keymap_status.contains("reloaded"));
}

#[test]
fn a_reload_with_edits_asks_first_and_reads_nothing() {
    let _root = IsolatedConfigRoot::new();
    let mut app = app_with_a_keyboard_change();
    let live = app.ui_state.keymap_profiles.clone();
    write_file_elsewhere(&app);

    let task = send(&mut app, KeymapReloadMsg::Requested);
    // Run whatever the update returned: no read may land before the answer.
    settle(&mut app, task);

    assert_eq!(
        app.ui_state.preferences_pages.keymap_reload,
        KeymapReloadState::Confirming
    );
    assert!(page_has(&app, CREATED), "the page keeps its edits");
    assert_eq!(app.ui_state.keymap_profiles, live);
    assert!(app.ui_state.preferences_dirty);
}

#[test]
fn cancel_keeps_the_page_and_its_edits() {
    let _root = IsolatedConfigRoot::new();
    let mut app = app_with_a_keyboard_change();
    let live = app.ui_state.keymap_profiles.clone();
    write_file_elsewhere(&app);
    let _ = send(&mut app, KeymapReloadMsg::Requested);

    let task = send(&mut app, KeymapReloadMsg::Cancelled);
    settle(&mut app, task);

    assert_eq!(
        app.ui_state.preferences_pages.keymap_reload,
        KeymapReloadState::Idle
    );
    assert!(page_has(&app, CREATED));
    assert!(!page_has(&app, ON_DISK));
    assert_eq!(app.ui_state.keymap_profiles, live);
    assert!(app.ui_state.preferences_dirty);
}

#[test]
fn a_confirmed_reload_discards_the_edits_and_loads_the_file() {
    let _root = IsolatedConfigRoot::new();
    let mut app = app_with_a_keyboard_change();
    let on_disk = write_file_elsewhere(&app);
    let _ = send(&mut app, KeymapReloadMsg::Requested);

    let task = send(&mut app, KeymapReloadMsg::Confirmed);
    assert!(
        page_has(&app, CREATED),
        "nothing is dropped before the read"
    );
    settle(&mut app, task);

    assert_eq!(app.ui_state.keymap_profiles, on_disk);
    assert_eq!(
        app.ui_state.preferences_keymap_editor.profile_set(),
        &on_disk
    );
    assert!(!page_has(&app, CREATED), "the edits were discarded");
    assert!(!app.ui_state.preferences_dirty);
    let compiled = app
        .ui_state
        .keymap_profiles
        .compile_active_in(&app.ui_state.i18n);
    assert_eq!(
        *app.ui_state.active_keymap, compiled,
        "the live keymap is recompiled"
    );
}

#[test]
fn a_read_failure_keeps_the_edits_and_the_live_set() {
    let _root = IsolatedConfigRoot::new();
    let mut app = app_with_a_keyboard_change();
    let live = app.ui_state.keymap_profiles.clone();
    let path = crate::keymap::config_path().unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "this is [not a shortcuts file").unwrap();
    let _ = send(&mut app, KeymapReloadMsg::Requested);

    let task = send(&mut app, KeymapReloadMsg::Confirmed);
    settle(&mut app, task);

    assert!(page_has(&app, CREATED), "the edits are kept");
    assert_eq!(app.ui_state.keymap_profiles, live);
    assert!(app.ui_state.preferences_dirty);
    let status = &app.ui_state.preferences_keymap_status;
    assert!(status.contains("Could not reload"), "{status:?}");
    assert_eq!(
        app.ui_state.preferences_pages.keymap_reload,
        KeymapReloadState::Idle
    );
}

#[test]
fn a_reload_is_refused_while_a_save_is_written() {
    let _root = IsolatedConfigRoot::new();
    let mut app = app_with_a_keyboard_change();
    let _ = app.update(Message::Preferences(PreferencesMsg::Inner(PrefMsg::Save)));
    assert!(app.ui_state.preferences_keymap_writing.is_some());

    let task = send(&mut app, KeymapReloadMsg::Requested);
    settle(&mut app, task);

    assert_eq!(
        app.ui_state.preferences_pages.keymap_reload,
        KeymapReloadState::Idle
    );
    assert!(
        app.ui_state
            .preferences_keymap_status
            .contains("still being written")
    );
}

/// A read still out when the page is discarded lands on nothing: the
/// reseeded page is not replaced behind the person's back.
#[test]
fn a_read_landing_after_a_discard_is_dropped() {
    let _root = IsolatedConfigRoot::new();
    let mut app = app_with_a_keyboard_change();
    let live = app.ui_state.keymap_profiles.clone();
    write_file_elsewhere(&app);
    let _ = send(&mut app, KeymapReloadMsg::Requested);
    let task = send(&mut app, KeymapReloadMsg::Confirmed);
    let _ = app.update(Message::Preferences(PreferencesMsg::Inner(
        PrefMsg::DiscardAndClose,
    )));

    settle(&mut app, task);

    assert_eq!(app.ui_state.keymap_profiles, live);
}

/// A read that lands while a save's write runs is dropped: the write's
/// result settles the page and the live set.
#[test]
fn a_read_landing_while_a_save_is_written_is_dropped() {
    let _root = IsolatedConfigRoot::new();
    let mut app = app_with_a_keyboard_change();
    let live = app.ui_state.keymap_profiles.clone();
    write_file_elsewhere(&app);
    let _ = send(&mut app, KeymapReloadMsg::Requested);
    let read = read_now(send(&mut app, KeymapReloadMsg::Confirmed));
    // Save's own task is not run: the write stays in flight.
    let _ = app.update(Message::Preferences(PreferencesMsg::Inner(PrefMsg::Save)));
    assert!(app.ui_state.preferences_keymap_writing.is_some());

    let task = land(&mut app, read);
    settle(&mut app, task);

    assert_eq!(app.ui_state.keymap_profiles, live, "the live set is kept");
    assert!(
        page_has(&app, CREATED),
        "the page keeps what is being saved"
    );
    assert!(!page_has(&app, ON_DISK));
    assert_eq!(
        app.ui_state.preferences_pages.keymap_reload,
        KeymapReloadState::Idle
    );
}

/// The page was edited while the file was read: the edits are not dropped
/// behind the person's back, the discard question is asked again.
#[test]
fn a_page_edited_during_the_read_is_asked_about_again() {
    let _root = IsolatedConfigRoot::new();
    let mut app = open_app();
    let live = app.ui_state.keymap_profiles.clone();
    write_file_elsewhere(&app);
    let read = read_now(send(&mut app, KeymapReloadMsg::Requested));
    let _ = app.update(Message::Preferences(PreferencesMsg::Inner(
        PrefMsg::KeymapCreateCustomProfile,
    )));

    let task = land(&mut app, read);
    settle(&mut app, task);

    assert_eq!(
        app.ui_state.preferences_pages.keymap_reload,
        KeymapReloadState::Confirming
    );
    assert!(page_has(&app, CREATED), "the edit made meanwhile is kept");
    assert!(!page_has(&app, ON_DISK));
    assert_eq!(app.ui_state.keymap_profiles, live);
    assert!(app.ui_state.preferences_dirty);
}

/// A save started and finished while the file was read: the read may hold
/// the file from before that write, so the file is read again and the live
/// set ends as what the file holds, the saved edits.
#[test]
fn a_save_landing_during_the_read_has_the_file_read_again() {
    let _root = IsolatedConfigRoot::new();
    let mut app = app_with_a_keyboard_change();
    let _ = send(&mut app, KeymapReloadMsg::Requested);
    // Read before the save: the file holds no custom profile yet.
    let read = read_now(send(&mut app, KeymapReloadMsg::Confirmed));
    let _ = app.update(Message::Preferences(PreferencesMsg::Inner(PrefMsg::Save)));
    super::keymap_save_tests::finish_keymap_write(&mut app);
    assert!(
        has_profile(&app.ui_state.keymap_profiles, CREATED),
        "fixture: the save landed"
    );

    let task = land(&mut app, read);
    settle(&mut app, task);

    let path = crate::keymap::config_path().unwrap();
    let on_disk = crate::keymap::load_profile_set_at(&path).unwrap();
    assert!(
        has_profile(&on_disk, CREATED),
        "fixture: the file holds the save"
    );
    assert_eq!(
        app.ui_state.keymap_profiles, on_disk,
        "the live set is the file"
    );
    assert_eq!(
        app.ui_state.preferences_keymap_editor.profile_set(),
        &on_disk
    );
    assert!(page_has(&app, CREATED), "the saved edits stay on the page");
    assert_eq!(
        app.ui_state.preferences_pages.keymap_reload,
        KeymapReloadState::Idle
    );
}
