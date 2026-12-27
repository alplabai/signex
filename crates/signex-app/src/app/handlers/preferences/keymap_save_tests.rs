//! Preferences Save writes the keyboard shortcuts in a task (#2969), only
//! over a file that still holds the live set (#3033). The page keeps its
//! edits until the write lands, and keeps them when it does not.

use std::path::Path;

use iced::Task;

use super::keymap_save::{KeymapCommit, write_keymap_draft};
use crate::app::{Message, PreferencesMsg, Signex};
use crate::config_root::isolated::IsolatedConfigRoot;
use crate::keymap::{AppCommandId, KeymapEditorModel, ShortcutBindingAction, ShortcutContext};
use crate::preferences::{KeymapDraftNotWritten, KeymapDraftWritten, PrefMsg, PrefNav};

fn send(app: &mut Signex, msg: PrefMsg) -> Task<Message> {
    app.update(Message::Preferences(PreferencesMsg::Inner(msg)))
}

/// The keymap write Save started, run now, with its result handed back to
/// the app as the runtime would. Save's own task is not run: its
/// `prefs.json` writes would race the tests that share that file.
pub(super) fn finish_keymap_write(app: &mut Signex) {
    assert!(
        app.ui_state.preferences_keymap_writing.is_some(),
        "Save started the keymap write"
    );
    let job = app.keymap_draft_job(crate::keymap::config_path().expect("a config root"));
    let written = write_keymap_draft(job);
    let _ = send(app, PrefMsg::KeymapDraftWritten(Box::new(written)));
}

/// A booted app with Preferences open and a new custom profile on the
/// Keyboard shortcuts page, not saved yet.
fn app_with_a_keyboard_change() -> Signex {
    let (mut app, _boot) = Signex::new();
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    let _ = send(&mut app, PrefMsg::KeymapCreateCustomProfile);
    assert!(app.ui_state.preferences_dirty, "fixture: the page changed");
    app
}

fn has_profile(set: &crate::keymap::ShortcutProfileSet, id: &str) -> bool {
    set.profiles().any(|profile| profile.id == id)
}

/// The custom profile the page creates first.
const CREATED: &str = "custom-1";

#[test]
fn save_hands_the_keymap_write_back_as_a_task_and_leaves_the_file_alone() {
    let _root = IsolatedConfigRoot::new();
    let mut app = app_with_a_keyboard_change();
    let path = crate::keymap::config_path().unwrap();

    let task = send(&mut app, PrefMsg::Save);

    assert!(!path.exists(), "update must not write the keymap inline");
    assert!(task.units() >= 1, "the write is handed back as a Task");
    assert!(app.ui_state.preferences_keymap_writing.is_some());
    assert!(!has_profile(&app.ui_state.keymap_profiles, CREATED));
    assert!(
        !app.ui_state.preferences_dirty,
        "the page reads as saving, not as unsaved"
    );
    assert!(app.ui_state.preferences_pages.dirty_pages.is_empty());
    assert!(
        !app.ui_state
            .preferences_page_differs(PrefNav::Keyboard, &app.document_state.settings),
        "the Keyboard page is not an unsaved change while it is written"
    );
}

/// The task Save itself returns (not one built again) writes the page and
/// reports back: a Save that dropped the keymap write fails here (#3340).
#[test]
fn the_task_save_returns_writes_the_page_and_ends_the_write() {
    let _root = IsolatedConfigRoot::new();
    let mut app = app_with_a_keyboard_change();
    let path = crate::keymap::config_path().unwrap();

    let task = send(&mut app, PrefMsg::Save);
    assert!(!path.exists(), "nothing is written before the task runs");
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, task)
        .expect("Save's task settles");

    assert!(has_profile(
        &crate::keymap::load_profile_set_at(&path).unwrap(),
        CREATED
    ));
    assert!(has_profile(&app.ui_state.keymap_profiles, CREATED));
    assert!(app.ui_state.preferences_keymap_writing.is_none());
}

/// Review finding: Discard & Close while the write runs, then reopen. The
/// page must not show the set the write started from, or the next OK would
/// write it back over the saved one.
#[test]
fn discard_and_reopen_while_the_write_runs_leaves_the_saved_page() {
    let _root = IsolatedConfigRoot::new();
    let mut app = app_with_a_keyboard_change();
    let saved = app
        .ui_state
        .preferences_keymap_editor
        .clone()
        .into_profiles();
    let _ = send(&mut app, PrefMsg::Save);
    let _ = send(&mut app, PrefMsg::DiscardAndClose);
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));

    finish_keymap_write(&mut app);

    assert_eq!(app.ui_state.keymap_profiles, saved);
    assert_eq!(app.ui_state.preferences_keymap_editor.profile_set(), &saved);
    assert!(!app.ui_state.preferences_dirty, "the page is clean");
    let _ = send(&mut app, PrefMsg::Save);
    assert!(
        app.ui_state.preferences_keymap_writing.is_none(),
        "the next OK writes nothing"
    );
}

/// Discard & Close while the write runs, and the write fails: the page is
/// reseeded from the live set, as the Discard asked.
#[test]
fn a_discard_held_over_a_failed_write_reseeds_the_page_from_the_live_set() {
    let _root = IsolatedConfigRoot::new();
    let mut app = app_with_a_keyboard_change();
    let live = app.ui_state.keymap_profiles.clone();
    let _ = send(&mut app, PrefMsg::Save);
    let _ = send(&mut app, PrefMsg::DiscardAndClose);
    std::fs::create_dir_all(crate::keymap::config_path().unwrap()).unwrap();

    finish_keymap_write(&mut app);

    assert_eq!(app.ui_state.keymap_profiles, live);
    assert_eq!(app.ui_state.preferences_keymap_editor.profile_set(), &live);
}

/// Discard & Close, then the write is refused because the file changed: the
/// page no longer holds the edits, so the status says they were not written
/// instead of advising an Export (#3340).
#[test]
fn a_changed_file_after_a_discard_says_the_discarded_edits_were_not_written() {
    let _root = IsolatedConfigRoot::new();
    let mut app = app_with_a_keyboard_change();
    let live = app.ui_state.keymap_profiles.clone();
    let set = app
        .ui_state
        .preferences_keymap_editor
        .clone()
        .into_profiles();
    let _ = send(&mut app, PrefMsg::Save);
    let _ = send(&mut app, PrefMsg::DiscardAndClose);

    let _ = send(
        &mut app,
        PrefMsg::KeymapDraftWritten(Box::new(KeymapDraftWritten {
            base: live,
            set,
            backup: None,
            outcome: Err(KeymapDraftNotWritten::ChangedOnDisk),
        })),
    );

    let status = &app.ui_state.preferences_keymap_status;
    assert!(status.contains("discarded were not written"), "{status:?}");
    assert!(!status.contains("Export"), "{status:?}");
}

#[test]
fn restore_from_backup_is_refused_while_the_write_runs() {
    let _root = IsolatedConfigRoot::new();
    let mut app = app_with_a_keyboard_change();
    let _ = send(&mut app, PrefMsg::Save);

    let _ = send(&mut app, PrefMsg::KeymapRestoreFromBackup);

    assert!(
        app.ui_state
            .preferences_keymap_status
            .contains("still being written"),
    );
    assert!(app.ui_state.preferences_keymap_writing.is_some());
}

/// A write that landed and was then replaced by a later change is not
/// reported as unsaved, and the later change stays live.
#[test]
fn a_write_replaced_after_it_landed_is_not_reported_as_failed() {
    let _root = IsolatedConfigRoot::new();
    let mut app = app_with_a_keyboard_change();
    let base = app.ui_state.keymap_profiles.clone();
    let set = app
        .ui_state
        .preferences_keymap_editor
        .clone()
        .into_profiles();
    let _ = send(&mut app, PrefMsg::Save);
    let mut later = KeymapEditorModel::new(base.clone());
    later.create_custom_from_active("later", "Later").unwrap();
    let later = later.into_profiles();
    app.ui_state.set_keymap_profiles(later.clone());

    let _ = send(
        &mut app,
        PrefMsg::KeymapDraftWritten(Box::new(KeymapDraftWritten {
            base,
            set,
            backup: None,
            outcome: Ok(()),
        })),
    );

    assert_eq!(app.ui_state.keymap_profiles, later);
    assert!(
        !app.ui_state
            .preferences_keymap_status
            .contains("Could not save")
    );
}

#[test]
fn the_written_result_makes_the_page_the_live_keymap_and_clears_dirty() {
    let _root = IsolatedConfigRoot::new();
    let mut app = app_with_a_keyboard_change();
    let _ = send(&mut app, PrefMsg::Save);

    finish_keymap_write(&mut app);

    let path = crate::keymap::config_path().unwrap();
    let on_disk = crate::keymap::load_profile_set_at(&path).unwrap();
    assert!(has_profile(&on_disk, CREATED));
    assert!(has_profile(&app.ui_state.keymap_profiles, CREATED));
    assert_eq!(
        app.ui_state.preferences_keymap_editor.profile_set(),
        &app.ui_state.keymap_profiles
    );
    assert!(app.ui_state.preferences_keymap_writing.is_none());
    assert!(!app.ui_state.preferences_dirty);
    assert!(
        app.ui_state
            .preferences_keymap_status
            .contains("shortcuts saved")
    );
}

/// The task Save hands back does the write and reports it, as the runtime
/// runs it.
#[test]
fn the_keymap_write_task_writes_the_file_and_reports_back() {
    let _root = IsolatedConfigRoot::new();
    let mut app = app_with_a_keyboard_change();
    let KeymapCommit::Writing(task) = app.commit_keymap_draft() else {
        panic!("a changed page starts a write");
    };

    crate::task_driver::TaskDriver::new()
        .settle(&mut app, task)
        .expect("the write settles");

    let path = crate::keymap::config_path().unwrap();
    assert!(has_profile(
        &crate::keymap::load_profile_set_at(&path).unwrap(),
        CREATED
    ));
    assert!(has_profile(&app.ui_state.keymap_profiles, CREATED));
    assert!(app.ui_state.preferences_keymap_writing.is_none());
}

#[test]
fn a_failed_write_keeps_the_page_and_says_why() {
    let _root = IsolatedConfigRoot::new();
    let mut app = app_with_a_keyboard_change();
    let page = app.ui_state.preferences_keymap_editor.clone();
    let live = app.ui_state.keymap_profiles.clone();
    let _ = send(&mut app, PrefMsg::Save);
    // A folder where the file goes: the write fails.
    std::fs::create_dir_all(crate::keymap::config_path().unwrap()).unwrap();

    finish_keymap_write(&mut app);

    assert_eq!(app.ui_state.preferences_keymap_editor, page, "draft kept");
    assert_eq!(app.ui_state.keymap_profiles, live, "live set unchanged");
    assert!(app.ui_state.preferences_dirty);
    assert!(app.ui_state.preferences_open);
    assert!(app.ui_state.preferences_keymap_writing.is_none());
    assert!(
        app.ui_state
            .preferences_keymap_status
            .contains("Could not save keyboard shortcuts"),
    );
}

/// Save and Close closes once the write landed, and not on a failure.
#[test]
fn save_and_close_waits_for_the_keymap_write() {
    let _root = IsolatedConfigRoot::new();
    let mut app = app_with_a_keyboard_change();
    let page = app.ui_state.preferences_keymap_editor.clone();
    let live = app.ui_state.keymap_profiles.clone();

    let _ = send(&mut app, PrefMsg::SaveAndClose);
    assert!(app.ui_state.preferences_open, "open while the write runs");
    assert_eq!(
        app.ui_state
            .preferences_keymap_writing
            .as_ref()
            .map(|w| w.close_after),
        Some(true)
    );
    let _ = send(
        &mut app,
        PrefMsg::KeymapDraftWritten(Box::new(KeymapDraftWritten {
            base: live,
            set: page.clone().into_profiles(),
            backup: None,
            outcome: Err(KeymapDraftNotWritten::WriteFailed("disk full".into())),
        })),
    );
    assert!(
        app.ui_state.preferences_open,
        "a failed write keeps it open"
    );
    assert_eq!(app.ui_state.preferences_keymap_editor, page);
    assert!(app.ui_state.preferences_keymap_status.contains("disk full"));

    let _ = send(&mut app, PrefMsg::SaveAndClose);
    finish_keymap_write(&mut app);
    assert!(!app.ui_state.preferences_open, "closed once it landed");
}

#[test]
fn an_unchanged_keyboard_page_writes_nothing() {
    let _root = IsolatedConfigRoot::new();
    let (mut app, _boot) = Signex::new();
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));

    let _ = send(&mut app, PrefMsg::Save);

    assert!(app.ui_state.preferences_keymap_writing.is_none());
    assert!(!crate::keymap::config_path().unwrap().exists());
    assert!(!app.ui_state.preferences_dirty);
}

fn keys_on_disk(path: &Path, command: &str) -> Vec<String> {
    let set = crate::keymap::load_profile_set_at(path).unwrap();
    let mine = set.profiles().find(|p| p.id == "mine").expect("mine");
    let command = AppCommandId::new(command).unwrap();
    mine.bindings
        .iter()
        .filter(|binding| binding.action == ShortcutBindingAction::Command(command.clone()))
        .flat_map(|binding| binding.triggers.iter().map(|t| t.config_text()))
        .collect()
}

/// #3033: a window reads the file at boot. Another program then gives a
/// command a key in the file. Neither a Save with no keyboard change nor one
/// with a keyboard change writes the window's older set over that key.
#[test]
fn a_save_never_writes_over_an_outside_edit_made_after_the_window_read_the_file() {
    let _root = IsolatedConfigRoot::new();
    let path = crate::keymap::config_path().unwrap();
    let mut seed = KeymapEditorModel::built_ins().unwrap();
    let active = seed.active_profile().id.clone();
    seed.create_custom_from_active("mine", "Mine").unwrap();
    seed.set_active_profile(active).unwrap();
    let mut outside = seed.clone();
    crate::keymap::save_profile_set_at(&path, &seed.into_profiles()).unwrap();
    let (mut window, _boot) = Signex::new();
    outside.set_active_profile("mine").unwrap();
    outside
        .assign_active_trigger(
            AppCommandId::new("open_compiled_design").unwrap(),
            ShortcutContext::Global,
            crate::keymap::ShortcutTrigger::parse("Ctrl+Alt+Q").unwrap(),
        )
        .unwrap();
    crate::keymap::save_profile_set_at(&path, &outside.into_profiles()).unwrap();
    assert_eq!(
        keys_on_disk(&path, "open_compiled_design"),
        ["Ctrl+Alt+Q"],
        "fixture: the outside edit wrote its key"
    );

    // Preferences OK with nothing changed on the keyboard page.
    let _ = window.update(Message::Preferences(PreferencesMsg::Open));
    let _ = send(&mut window, PrefMsg::Save);
    assert!(window.ui_state.preferences_keymap_writing.is_none());
    assert_eq!(keys_on_disk(&path, "open_compiled_design"), ["Ctrl+Alt+Q"]);

    // A keyboard change of the window's own: refused, the page kept.
    let _ = send(&mut window, PrefMsg::KeymapCreateCustomProfile);
    let page = window.ui_state.preferences_keymap_editor.clone();
    let _ = send(&mut window, PrefMsg::Save);
    finish_keymap_write(&mut window);

    assert_eq!(keys_on_disk(&path, "open_compiled_design"), ["Ctrl+Alt+Q"]);
    assert!(
        window
            .ui_state
            .preferences_keymap_status
            .contains("changed elsewhere"),
    );
    assert!(
        window
            .ui_state
            .preferences_keymap_status
            .contains("Reload from disk loads it and drops these edits"),
        "the refusal points at the banner's Reload from disk (#3325)"
    );
    assert_eq!(window.ui_state.preferences_keymap_editor, page);
    assert!(window.ui_state.preferences_dirty);
}
