//! #3892: a full-window surface posts a short notice through the shell's
//! toasts, with their look, timeout and dismissal.

use iced::Size;
use signex_i18n::{MessageId, Translatable, ids};

use super::tests::{FOCUS, app_with_focus, surface};
use crate::app::toast::ToastMsg;
use crate::app::{Message, Signex, UiMsg};
use crate::layout_probe::lay_out_texts;

/// What the notice says: no other text of the window.
const NOTICE: MessageId = ids::PANELS_TODO_EMPTY_TITLE;

fn entered() -> Signex {
    let (mut app, _) = app_with_focus();
    let _ = app.update(surface(&app, FOCUS).enter_message());
    app
}

#[test]
fn a_notice_from_a_surface_is_a_shell_toast() {
    let mut app = entered();
    let _ = app.update(surface(&app, FOCUS).notice_message(NOTICE));
    let shown = app.ui_state.toasts.shown();
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].text, Translatable::from(NOTICE));
    assert!(shown[0].undo.is_none() && shown[0].opens.is_none());
}

#[test]
fn a_notice_closes_on_its_own_timeout() {
    let mut app = entered();
    let _ = app.update(surface(&app, FOCUS).notice_message(NOTICE));
    let id = app.ui_state.toasts.shown()[0].id;
    let _ = app.update(Message::Ui(UiMsg::Toast(ToastMsg::Expired(id))));
    assert!(app.ui_state.toasts.shown().is_empty());
}

#[test]
fn a_notice_for_a_surface_no_installed_extension_adds_posts_nothing() {
    let app = entered();
    let (mut bare, _boot) = Signex::new();
    let _ = bare.update(surface(&app, FOCUS).notice_message(NOTICE));
    assert!(bare.ui_state.toasts.shown().is_empty());
}

#[test]
fn the_notice_is_drawn_over_the_surface() {
    let mut app = entered();
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    app.ui_state.window_size = (1280.0, 900.0);
    let _ = app.update(surface(&app, FOCUS).notice_message(NOTICE));
    let said = signex_i18n::I18n::en_us()
        .message(NOTICE, &[])
        .into_string();
    let texts = lay_out_texts(app.view(main), Size::new(1280.0, 900.0));
    assert!(
        texts.iter().any(|laid| laid.text.contains(&said)),
        "{said:?} not drawn"
    );
}
