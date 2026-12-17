//! The in-window card of a per-browser library dialog keeps its in-window
//! layout while another browser has that dialog detached (#3739).

use std::path::Path;

use crate::app::Signex;
use crate::app::state::{ModalId, WindowKind};

#[test]
fn a_detached_edit_row_does_not_make_the_in_window_card_fill_a_window() {
    let (mut app, _boot) = Signex::new();
    app.ui_state.windows.insert(
        iced::window::Id::unique(),
        WindowKind::DetachedModal(ModalId::LibraryEditRow),
    );
    assert!(!app.dialog_fills_window(ModalId::LibraryEditRow, None));
    assert!(app.dialog_fills_window(ModalId::LibraryEditRow, Some(Path::new("/libs/a.snxlib"))));
}

#[test]
fn a_detached_singleton_dialog_fills_its_window() {
    let (mut app, _boot) = Signex::new();
    assert!(!app.dialog_fills_window(ModalId::LibraryPicker, None));
    app.ui_state.windows.insert(
        iced::window::Id::unique(),
        WindowKind::DetachedModal(ModalId::LibraryPicker),
    );
    assert!(app.dialog_fills_window(ModalId::LibraryPicker, None));
}
