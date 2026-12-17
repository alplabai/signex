//! Preferences ▸ Keyboard shortcuts as drawn after `Signex::update`: the
//! not-saved banner shows only after a save failed or was refused (a file
//! changed on disk included), and Reload from disk asks before it drops
//! the page's edits (#3325).

use iced::Size;

use crate::app::{Message, PreferencesMsg, Signex};
use crate::layout_probe::{lay_out_texts, messages_on_click};
use crate::preferences::{
    KeymapDraftNotWritten, KeymapDraftWritten, KeymapReloadMsg, KeymapReloadState, PrefMsg, PrefNav,
};

const WINDOW: Size = Size::new(1000.0, 4000.0);
const RELOAD: &str = "Reload from disk";
const QUESTION: &str = "Discard your unsaved shortcut changes and load the file from disk?";

fn send(app: &mut Signex, msg: PrefMsg) {
    let _ = app.update(Message::Preferences(PreferencesMsg::Inner(msg)));
}

/// Preferences open on the Keyboard shortcuts page, with an unsaved edit.
fn edited_page() -> Signex {
    let (mut app, _boot) = Signex::new();
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    send(&mut app, PrefMsg::Nav(PrefNav::Keyboard));
    send(&mut app, PrefMsg::KeymapCreateCustomProfile);
    app
}

/// Save's write result, as the task hands it back.
fn save_ended(app: &mut Signex, outcome: Result<(), KeymapDraftNotWritten>) {
    let base = app.ui_state.keymap_profiles.clone();
    let set = app
        .ui_state
        .preferences_keymap_editor
        .clone()
        .into_profiles();
    send(
        app,
        PrefMsg::KeymapDraftWritten(Box::new(KeymapDraftWritten {
            base,
            set,
            backup: None,
            outcome,
        })),
    );
}

fn page_texts(app: &Signex) -> Vec<String> {
    let body = crate::preferences::view_body(app.preferences_view_inputs());
    lay_out_texts(body, WINDOW)
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

fn shows(texts: &[String], wanted: &str) -> bool {
    texts.iter().any(|t| t == wanted)
}

fn click(app: &Signex, label: &str) -> Vec<PrefMsg> {
    let body = crate::preferences::view_body(app.preferences_view_inputs());
    messages_on_click(body, WINDOW, label)
}

#[test]
fn no_banner_on_an_edited_page_that_was_not_saved() {
    let app = edited_page();
    let shown = page_texts(&app);
    assert!(!shows(&shown, RELOAD), "{shown:?}");
    assert!(!shows(&shown, QUESTION), "{shown:?}");
}

#[test]
fn a_file_changed_on_disk_shows_the_reason_once_with_reload() {
    let mut app = edited_page();
    save_ended(&mut app, Err(KeymapDraftNotWritten::ChangedOnDisk));
    let reason = app
        .ui_state
        .preferences_keymap_status
        .en_us()
        .replace(['\u{2068}', '\u{2069}'], "");
    assert!(reason.starts_with("Could not save"), "{reason}");

    let shown = page_texts(&app);
    assert!(shows(&shown, RELOAD), "{shown:?}");
    let times = shown.iter().filter(|t| **t == reason).count();
    assert_eq!(times, 1, "the banner, not the status line too: {shown:?}");
    assert!(
        click(&app, RELOAD)
            .iter()
            .any(|m| matches!(m, PrefMsg::KeymapReload(KeymapReloadMsg::Requested))),
        "Reload from disk asks for a reload"
    );
}

#[test]
fn a_failed_write_and_a_refused_backup_show_the_banner() {
    for failure in [
        KeymapDraftNotWritten::WriteFailed("disk full".into()),
        KeymapDraftNotWritten::BackupFailed("read-only".into()),
    ] {
        let mut app = edited_page();
        save_ended(&mut app, Err(failure.clone()));
        let shown = page_texts(&app);
        assert!(shows(&shown, RELOAD), "{failure:?}: {shown:?}");
    }
}

#[test]
fn a_save_that_lands_shows_no_banner_and_clears_one() {
    let mut app = edited_page();
    save_ended(&mut app, Err(KeymapDraftNotWritten::ChangedOnDisk));
    assert!(shows(&page_texts(&app), RELOAD));

    save_ended(&mut app, Ok(()));
    let shown = page_texts(&app);
    assert!(!shows(&shown, RELOAD), "{shown:?}");
}

#[test]
fn reopening_preferences_drops_the_banner() {
    let mut app = edited_page();
    save_ended(&mut app, Err(KeymapDraftNotWritten::ChangedOnDisk));
    send(&mut app, PrefMsg::DiscardAndClose);
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    send(&mut app, PrefMsg::Nav(PrefNav::Keyboard));
    let shown = page_texts(&app);
    assert!(!shows(&shown, RELOAD), "{shown:?}");
}

#[test]
fn reload_with_edits_asks_with_reload_and_cancel() {
    let mut app = edited_page();
    save_ended(&mut app, Err(KeymapDraftNotWritten::ChangedOnDisk));
    send(&mut app, PrefMsg::KeymapReload(KeymapReloadMsg::Requested));
    assert_eq!(
        app.ui_state.preferences_pages.keymap_reload,
        KeymapReloadState::Confirming
    );

    let shown = page_texts(&app);
    assert!(shows(&shown, QUESTION), "{shown:?}");
    assert!(shows(&shown, "Reload"), "{shown:?}");
    assert!(shows(&shown, "Cancel"), "{shown:?}");
    assert!(
        click(&app, "Reload")
            .iter()
            .any(|m| matches!(m, PrefMsg::KeymapReload(KeymapReloadMsg::Confirmed)))
    );
    assert!(
        click(&app, "Cancel")
            .iter()
            .any(|m| matches!(m, PrefMsg::KeymapReload(KeymapReloadMsg::Cancelled)))
    );
    assert!(
        click(&app, RELOAD).is_empty(),
        "the banner's button is inert while the question is open"
    );

    send(&mut app, PrefMsg::KeymapReload(KeymapReloadMsg::Cancelled));
    let shown = page_texts(&app);
    assert!(!shows(&shown, QUESTION), "{shown:?}");
    assert!(shows(&shown, RELOAD), "Cancel keeps the banner: {shown:?}");
}
