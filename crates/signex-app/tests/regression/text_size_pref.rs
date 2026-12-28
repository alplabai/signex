//! #4084 — the Text size preference: the draft previews live in the
//! Preferences dialog and the threaded panels, Cancel drops it, Save keeps
//! it and writes it, a restart reads it back, and a draft out of range is
//! clamped.

use signex_app::app::{Message, PreferencesMsg, Signex};
use signex_app::preferences::PrefMsg;
use signex_app::styles::TextScale;
use signex_app::text_size::scale_for_px;

fn inner(msg: PrefMsg) -> Message {
    Message::Preferences(PreferencesMsg::Inner(msg))
}

fn open_at_default() -> Signex {
    let (mut app, _t) = Signex::new();
    app.ui_state.text_size_px = 12;
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    assert_eq!(app.ui_state.text_scale, TextScale::DEFAULT);
    app
}

#[test]
fn the_draft_previews_in_the_dialog_and_the_panels() {
    let mut app = open_at_default();
    let _ = app.update(inner(PrefMsg::DraftTextSizePx(16)));
    assert_eq!(app.ui_state.preferences_draft_text_size_px, 16);
    // The scale the dialog and the threaded panels draw with.
    assert_eq!(app.ui_state.text_scale, scale_for_px(16));
    assert_eq!(app.document_view.panel_ctx.text_scale, scale_for_px(16));
    assert!(app.ui_state.text_scale.type_scale.body > TextScale::DEFAULT.type_scale.body);
    // Not saved yet: the committed size is unchanged and the page is dirty.
    assert_eq!(app.ui_state.text_size_px, 12);
    assert!(
        app.ui_state
            .preferences_draft_differs(&app.document_state.settings)
    );
}

#[test]
fn cancel_drops_the_previewed_size() {
    let mut app = open_at_default();
    let _ = app.update(inner(PrefMsg::DraftTextSizePx(15)));
    assert_eq!(app.ui_state.text_scale, scale_for_px(15));

    let _ = app.update(inner(PrefMsg::DiscardAndClose));
    assert_eq!(app.ui_state.preferences_draft_text_size_px, 12);
    assert_eq!(app.ui_state.text_size_px, 12);
    assert_eq!(app.ui_state.text_scale, TextScale::DEFAULT);
    assert_eq!(app.document_view.panel_ctx.text_scale, TextScale::DEFAULT);
    assert!(
        !app.ui_state
            .preferences_draft_differs(&app.document_state.settings)
    );
}

#[test]
fn a_draft_outside_the_range_is_clamped() {
    let mut app = open_at_default();
    let _ = app.update(inner(PrefMsg::DraftTextSizePx(3)));
    assert_eq!(app.ui_state.preferences_draft_text_size_px, 10);
    assert_eq!(app.ui_state.text_scale, TextScale::from_base(10.0));
    let _ = app.update(inner(PrefMsg::DraftTextSizePx(200)));
    assert_eq!(app.ui_state.preferences_draft_text_size_px, 16);
    assert_eq!(app.ui_state.text_scale, TextScale::from_base(16.0));
}

#[test]
fn saving_applies_and_persists_the_size_and_a_restart_reads_it_back() {
    let _serial = crate::preferences_prefs_recovery::serial();
    let _guard = crate::preferences_prefs_recovery::PrefsPathGuard::capture();
    let mut app = open_at_default();
    let _ = app.update(inner(PrefMsg::DraftTextSizePx(14)));

    {
        let task = app.update(inner(PrefMsg::Save));
        crate::drive::drive(&mut app, task);
    }

    assert_eq!(app.ui_state.text_size_px, 14);
    assert_eq!(app.ui_state.text_scale, scale_for_px(14));
    assert!(
        !app.ui_state
            .preferences_draft_differs(&app.document_state.settings)
    );
    assert_eq!(signex_app::fonts::read_text_size_pref(), 14);
    let (restarted, _t) = Signex::new();
    assert_eq!(restarted.ui_state.text_size_px, 14);
    assert_eq!(restarted.ui_state.preferences_draft_text_size_px, 14);
    assert_eq!(restarted.ui_state.text_scale, scale_for_px(14));
    assert_eq!(
        restarted.document_view.panel_ctx.text_scale,
        scale_for_px(14)
    );
}
