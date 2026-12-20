//! Preferences Save commits only while Preferences is open (#4039). A Save
//! sent with the dialog closed turned "Allow agent connections" on from a
//! draft nobody saw; it now changes nothing.

use crate::app::{Message, PreferencesMsg, Signex};
use crate::preferences::PrefMsg;

fn send(app: &mut Signex, msg: PrefMsg) {
    let _ = app.update(Message::Preferences(PreferencesMsg::Inner(msg)));
}

/// A booted app with Preferences closed and agent connections off.
fn app_with_preferences_closed() -> Signex {
    let (mut app, _boot) = Signex::new();
    app.ui_state.agent_connections_enabled = false;
    app.ui_state.preferences_draft_agent_connections_enabled = false;
    assert!(
        !app.ui_state.preferences_open,
        "fixture: Preferences is closed"
    );
    app
}

#[test]
fn a_save_with_preferences_closed_leaves_agent_connections_off() {
    for save in [PrefMsg::Save, PrefMsg::SaveAndClose] {
        let mut app = app_with_preferences_closed();
        send(&mut app, PrefMsg::DraftAgentConnectionsEnabled(true));
        send(&mut app, save.clone());
        assert!(!app.ui_state.agent_connections_enabled, "{save:?}");
        assert!(!app.ui_state.preferences_open, "{save:?}: nothing opened");
    }
}

#[test]
fn the_persons_toggle_and_save_in_open_preferences_still_turn_it_on() {
    let mut app = app_with_preferences_closed();
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    send(&mut app, PrefMsg::DraftAgentConnectionsEnabled(true));
    assert!(
        !app.ui_state.agent_connections_enabled,
        "a draft until Save"
    );
    send(&mut app, PrefMsg::Save);
    assert!(app.ui_state.agent_connections_enabled);
}
