//! Preferences ▸ Appearance ▸ Active bar size (#2710): it persists, a bad
//! saved value reads Small, and Save applies it at once without a restart.

use crate::active_bar::ActiveBarSize;
use crate::app::{Message, PreferencesMsg, Signex};
use crate::fonts::{read_active_bar_size_pref_from, write_active_bar_size_pref_at};
use crate::preferences::PrefMsg;

fn send(app: &mut Signex, msg: PrefMsg) {
    let _ = app.update(Message::Preferences(PreferencesMsg::Inner(msg)));
}

#[test]
fn the_preference_defaults_to_small_and_a_bad_value_reads_small() {
    assert_eq!(read_active_bar_size_pref_from(None), ActiveBarSize::Small);
    for bad in [
        serde_json::json!({ "active_bar_size": "huge" }),
        serde_json::json!({ "active_bar_size": 2 }),
        serde_json::json!({}),
    ] {
        assert_eq!(
            read_active_bar_size_pref_from(Some(&bad)),
            ActiveBarSize::Small,
            "{bad}"
        );
    }
}

#[test]
fn every_size_persists_and_round_trips() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("prefs.json");
    for size in [
        ActiveBarSize::Large,
        ActiveBarSize::Medium,
        ActiveBarSize::Small,
    ] {
        write_active_bar_size_pref_at(&path, size);
        let saved: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(saved["active_bar_size"], size.as_pref());
        assert_eq!(read_active_bar_size_pref_from(Some(&saved)), size);
    }
}

/// A saved size is the bar's size from the first frame after a restart,
/// and the Preferences draft starts from it.
#[test]
fn startup_reads_the_saved_size() {
    for size in ActiveBarSize::ALL {
        let prefs = serde_json::json!({ "active_bar_size": size.as_pref() });
        let (app, _boot) = Signex::new_boxed_from(
            Some(&prefs),
            signex_commands::admission::ConfineRule::desktop(),
        );
        assert_eq!(app.ui_state.active_bar_size, size);
        assert_eq!(app.ui_state.preferences_draft_active_bar_size, size);
    }
    let (app, _boot) =
        Signex::new_boxed_from(None, signex_commands::admission::ConfineRule::desktop());
    assert_eq!(app.ui_state.active_bar_size, ActiveBarSize::Small);
}

/// A draft changes nothing until Save; Save sizes the bar at once, with no
/// restart, and reopening Preferences shows the saved size.
#[test]
fn save_applies_the_size_at_once() {
    let (mut app, _boot) = Signex::new();
    app.ui_state.active_bar_size = ActiveBarSize::Small;
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    assert_eq!(
        app.ui_state.preferences_draft_active_bar_size,
        ActiveBarSize::Small
    );

    send(&mut app, PrefMsg::DraftActiveBarSize(ActiveBarSize::Large));
    assert_eq!(
        app.ui_state.active_bar_size,
        ActiveBarSize::Small,
        "a draft changes nothing until Save"
    );

    send(&mut app, PrefMsg::Save);
    assert_eq!(app.ui_state.active_bar_size, ActiveBarSize::Large);
    let window = app
        .ui_state
        .main_window_id
        .unwrap_or_else(iced::window::Id::unique);
    assert_eq!(
        app.canvas_view_prefs(window).active_bar_size,
        ActiveBarSize::Large,
        "the canvas hit-test reads the saved size on the next frame"
    );

    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    assert_eq!(
        app.ui_state.preferences_draft_active_bar_size,
        ActiveBarSize::Large
    );
}
