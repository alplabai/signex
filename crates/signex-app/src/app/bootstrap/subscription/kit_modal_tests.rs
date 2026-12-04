//! A modal built on `kit::modal` claims Esc through the ladder with its own
//! close message, and Enter through its default action: the registration is
//! its spec's keys, so no kit modal can leak Esc to the canvas tool.

use super::*;
use crate::kit::modal::{ModalKeys, ModalSize, ModalSpec};
use signex_i18n::UserText;

fn close() -> Message {
    Message::Overlay(OverlayMsg::CloseKeyboardShortcuts)
}

fn confirm() -> Message {
    Message::Overlay(OverlayMsg::DismissFirstRunTour)
}

fn spec() -> ModalSpec<'static, Message> {
    ModalSpec::new(
        "test",
        UserText::new("Test").into(),
        ModalSize::Medium,
        close(),
    )
    .on_enter(confirm())
}

fn only_kit(keys: Vec<ModalKeys<Message>>) -> Option<Message> {
    OpenOverlays {
        kit_modals: keys,
        ..OpenOverlays::default()
    }
    .escape_message()
}

/// Esc with a kit modal open is the modal's close message, not the tool
/// reset; the frontmost (last) modal wins.
#[test]
fn a_kit_modal_claims_escape_with_its_close_message() {
    let claimed = only_kit(vec![spec().keys()]);
    assert_eq!(format!("{claimed:?}"), format!("{:?}", Some(close())));
    let mut front = spec();
    front.close = confirm();
    let stacked = only_kit(vec![spec().keys(), front.keys()]);
    assert_eq!(format!("{stacked:?}"), format!("{:?}", Some(confirm())));
}

/// The spec registers Enter as its default action, and none when it has no
/// default, which the Enter claim then swallows.
#[test]
fn a_kit_modal_registers_its_default_enter_action() {
    let keys = spec().keys();
    assert_eq!(
        format!("{:?}", keys.enter),
        format!("{:?}", Some(confirm()))
    );
    let quiet = ModalSpec::new(
        "quiet",
        UserText::new("Quiet").into(),
        ModalSize::Small,
        close(),
    );
    assert!(quiet.keys().enter.is_none());
}

/// The mirror of `every_modal_claims_escape` for the kit: every modal the app
/// registers on the kit claims Esc. Empty until a modal moves onto the kit; a
/// modal that does cannot register without a close message.
#[test]
fn every_kit_modal_claims_escape() {
    let (app, _boot) = Signex::new();
    for keys in app.kit_modal_keys() {
        let claimed = only_kit(vec![keys.clone()]);
        assert_eq!(
            format!("{claimed:?}"),
            format!("{:?}", Some(keys.escape.clone())),
            "{}",
            keys.id
        );
    }
}
