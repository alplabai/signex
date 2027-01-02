//! A modal built on `kit::modal` claims Esc through the ladder with its own
//! close message, and Enter through its default action: the registration is
//! its spec's keys, so no kit modal can leak Esc to the canvas tool. Only
//! the frontmost overlay in `PAINT_ORDER` claims them: a kit modal hidden
//! under another dialog takes neither key.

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

fn only_kit(keys: Vec<(OverlayId, ModalKeys<Message>)>) -> Option<Message> {
    OpenOverlays {
        kit_modals: keys,
        ..OpenOverlays::default()
    }
    .escape_message()
}

fn debug<T: std::fmt::Debug>(value: T) -> String {
    format!("{value:?}")
}

/// Esc with a kit modal open is the modal's close message, not the tool
/// reset; of two, the one painted later wins, whatever the list's order.
#[test]
fn a_kit_modal_claims_escape_with_its_close_message() {
    let claimed = only_kit(vec![(OverlayId::CreateRooms, spec().keys())]);
    assert_eq!(debug(claimed), debug(Some(close())));
    let mut front = spec();
    front.close = confirm();
    let stacked = only_kit(vec![
        (OverlayId::CreateRooms, front.keys()),
        (OverlayId::ProjectCloseConfirm, spec().keys()),
    ]);
    assert_eq!(
        debug(stacked),
        debug(Some(confirm())),
        "Create Rooms paints later"
    );
}

/// A dialog painted over a kit modal: its name, how it opens in the
/// snapshot, and its overlay.
type SnapshotCover = (&'static str, fn(&mut OpenOverlays), OverlayId);

/// A dialog painted over a kit modal: its name and how it opens in the app.
type AppCover = (&'static str, fn(&mut Signex));

/// A kit modal under a dialog that paints after it claims neither Esc nor
/// Enter: Esc is that dialog's close, and the kit has nothing in front.
#[test]
fn a_kit_modal_under_another_dialog_claims_nothing() {
    let covers: [SnapshotCover; 3] = [
        ("ERC", |o| o.erc_open = true, OverlayId::ErcDialog),
        (
            "Annotate",
            |o| o.annotate_open = true,
            OverlayId::AnnotateDialog,
        ),
        (
            "Library Picker",
            |o| o.library_picker_open = true,
            OverlayId::LibraryPicker,
        ),
    ];
    for (name, open, id) in covers {
        let mut overlays = OpenOverlays {
            app_quit_confirm_open: true,
            kit_modals: vec![(OverlayId::AppQuitConfirm, spec().keys())],
            ..OpenOverlays::default()
        };
        assert!(overlays.kit_modal_in_front().is_some(), "{name}: control");
        open(&mut overlays);
        assert!(overlays.kit_modal_in_front().is_none(), "{name}");
        assert_eq!(
            debug(overlays.escape_message()),
            debug(overlays.rung(id)),
            "{name}"
        );
    }
}

/// #4039: a kit modal painted as a canvas overlay is not painted under a
/// full-window surface, so it claims neither Esc nor Enter there; the Esc
/// goes on to leave the surface.
#[test]
fn a_kit_modal_painted_as_a_canvas_overlay_claims_nothing_under_a_surface() {
    let id = OverlayId::FootprintMoveBy;
    assert!(id.is_canvas_overlay(), "fixture: a canvas overlay");
    let mut overlays = OpenOverlays {
        kit_modals: vec![(id, spec().keys())],
        ..OpenOverlays::default()
    };
    assert_eq!(
        debug(overlays.escape_message()),
        debug(Some(close())),
        "control: on the canvas it claims Esc"
    );
    overlays.surface_covers_canvas = true;
    assert!(overlays.kit_modal_in_front().is_none());
    assert!(overlays.escape_message().is_none());
}

/// The spec registers Enter as its default action, and none when it has no
/// default, which the Enter claim then swallows.
#[test]
fn a_kit_modal_registers_its_default_enter_action() {
    let keys = spec().keys();
    assert_eq!(debug(keys.enter), debug(Some(confirm())));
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
    for (id, keys) in app.kit_modals_by_overlay() {
        let claimed = only_kit(vec![(id, keys.clone())]);
        assert_eq!(
            debug(claimed),
            debug(Some(keys.escape.clone())),
            "{}",
            keys.id
        );
    }
}

fn press_enter() -> iced::keyboard::Event {
    use iced::keyboard::{Key, Location, Modifiers, key};
    iced::keyboard::Event::KeyPressed {
        key: Key::Named(key::Named::Enter),
        modified_key: Key::Named(key::Named::Enter),
        physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
        location: Location::Standard,
        modifiers: Modifiers::default(),
        text: None,
        repeat: false,
    }
}

fn open_close_project(app: &mut Signex) {
    let project_id = app.document_state.mint_project_id();
    app.ui_state.project_close_confirm = Some(Box::new(crate::app::ProjectCloseConfirmState {
        project_id,
        project_name: "P".into(),
        dirty_paths: vec![std::path::PathBuf::from("a.snxsch")],
        shown_work: Default::default(),
        dirty_rows: Vec::new(),
        kept_paths: Vec::new(),
        sheet_refs: Default::default(),
    }));
}

/// Close Project opened while Create Rooms is up paints under it (#3529):
/// Enter and Esc go to Create Rooms, the dialog the user sees, and the
/// hidden Close Project neither saves all nor closes.
#[test]
fn create_rooms_over_close_project_takes_enter_and_escape() {
    use crate::app::rooms::{CreateRoomsDialog, CreateRoomsMsg};
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = crate::app::rooms::tests::app_with(dir.path());
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    open_close_project(&mut app);
    let save_all = Message::Project(ProjectMsg::CloseConfirm(ProjectCloseChoice::SaveAll));
    // Control: alone, Close Project takes Enter as Save All.
    assert_eq!(
        debug(app.route_key_for_test(main, &press_enter())),
        debug(Some(save_all.clone()))
    );
    app.ui_state.rooms.create = Some(Box::new(CreateRoomsDialog::new(
        path,
        "project.snxprj".into(),
        crate::app::rooms::tests::sheets(),
    )));
    let cancelled = Message::from(CreateRoomsMsg::Cancelled);
    let front = app.kit_modal_in_front().expect("Create Rooms is in front");
    assert_eq!(debug(&front.escape), debug(&cancelled));
    assert!(app.confirm_in_front().is_none(), "Close Project is hidden");
    assert!(
        app.route_key_for_test(main, &press_enter()).is_none(),
        "Create Rooms swallows Enter"
    );
    let esc = app.escape_overlay_message().expect("Esc is claimed");
    assert_eq!(debug(&esc), debug(&cancelled));
    let _ = app.update(esc);
    assert!(app.ui_state.rooms.create.is_none(), "Create Rooms closes");
    assert!(
        app.ui_state.project_close_confirm.is_some(),
        "the hidden Close Project is untouched"
    );
}

/// Exit asked for while ERC, Annotate or the Library Picker is open paints
/// under that dialog: Esc closes the dialog, Enter is not the Exit confirm's,
/// and the confirm stays open. The listed sheet is really unsaved: after
/// every update `prune_settled_quit_confirm` drops a path that is not, and
/// closes a prompt left with none.
#[test]
fn exit_confirm_under_a_dialog_takes_neither_key() {
    let covers: [AppCover; 3] = [
        ("ERC", |app| app.ui_state.erc_dialog_open = true),
        ("Annotate", |app| app.ui_state.annotate_dialog_open = true),
        ("Library Picker", |app| {
            app.library.picker = Some(crate::library::state::PickerState::default())
        }),
    ];
    let quit_cancel = Message::Project(ProjectMsg::AppQuitConfirm(ProjectCloseChoice::Cancel));
    for (name, open) in covers {
        let (mut app, _boot) = Signex::new();
        app.ui_state.first_run_tour_open = false;
        let sheet = std::path::PathBuf::from("a.snxsch");
        app.document_state.mark_document_dirty(&sheet);
        app.ui_state.app_quit_confirm = Some(crate::app::AppQuitConfirmState {
            dirty_paths: vec![sheet],
            dirty_rows: Vec::new(),
            keymap_draft: false,
        });
        assert_eq!(
            debug(app.escape_overlay_message()),
            debug(Some(quit_cancel.clone())),
            "{name}: control"
        );
        open(&mut app);
        assert!(app.kit_modal_in_front().is_none(), "{name}: Enter");
        let esc = app.escape_overlay_message().expect("Esc is claimed");
        assert_ne!(debug(&esc), debug(&quit_cancel), "{name}: Esc");
        let _ = app.update(esc);
        assert!(app.ui_state.app_quit_confirm.is_some(), "{name}: untouched");
    }
}
