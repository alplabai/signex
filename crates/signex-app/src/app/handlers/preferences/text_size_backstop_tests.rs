//! #4084: a Preferences window destroyed with a text-size draft still
//! previewing (the backstop in `dispatch`, outside the guarded close paths)
//! leaves no panel context, main's or an undocked window's, at the
//! previewed size.

use crate::app::state::{ModalId, WindowKind};
use crate::app::{Message, PreferencesMsg, Signex, WindowMsg};
use crate::preferences::PrefMsg;
use crate::styles::TextScale;

#[test]
fn a_destroyed_preferences_window_stops_the_text_size_preview_everywhere() {
    let (mut app, _boot) = Signex::new();
    app.ui_state.text_size_px = 12;
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    let prefs_window = iced::window::Id::unique();
    app.ui_state.windows.insert(
        prefs_window,
        WindowKind::DetachedModal(ModalId::Preferences),
    );
    let undocked = iced::window::Id::unique();
    let undocked_ctx = app.document_view.panel_ctx.clone();
    app.document_view
        .window_panel_ctx
        .insert(undocked, undocked_ctx);

    let _ = app.update(Message::Preferences(PreferencesMsg::Inner(
        PrefMsg::DraftTextSizePx(16),
    )));
    let previewed = crate::text_size::scale_for_px(16);
    assert!(app.ui_state.preferences_dirty);
    assert_eq!(app.document_view.panel_ctx.text_scale, previewed);
    assert_eq!(
        app.document_view.window_panel_ctx[&undocked].text_scale,
        previewed
    );

    let _ = app.update(Message::Window(WindowMsg::SecondaryWindowClosed(
        prefs_window,
    )));
    assert!(!app.ui_state.preferences_open);
    assert_eq!(app.ui_state.text_scale, TextScale::DEFAULT);
    assert_eq!(app.document_view.panel_ctx.text_scale, TextScale::DEFAULT);
    assert_eq!(
        app.document_view.window_panel_ctx[&undocked].text_scale,
        TextScale::DEFAULT
    );
}
