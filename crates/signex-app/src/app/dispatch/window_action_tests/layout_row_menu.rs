//! #3666: the Modules, Net Classes and ERC panels' row menu belongs to the
//! window whose panel opened it, as the Components and Projects menus do:
//! opened in an undocked window it paints there and not in main, and the
//! window's close drops it.

use super::*;
use crate::app::schematic_layout::RowMenuTarget;

fn right_press_in(f: &mut Fixture, window: iced::window::Id, target: RowMenuTarget) {
    let panel = crate::panels::modules::row_menu(target);
    let message = f.app.scope_dock_message(
        window,
        Message::Dock(crate::dock::DockMessage::Panel(panel)),
    );
    let _ = f.app.update(message);
}

#[test]
fn a_layout_row_menu_opened_in_an_undocked_window_paints_there_and_its_close_drops_it() {
    let mut f = fixture();
    let window = f.window;
    let panel = crate::panels::modules::row_menu(RowMenuTarget::Module("buck_1".into()));
    let scoped = f.app.scope_dock_message(
        window,
        Message::Dock(crate::dock::DockMessage::Panel(panel)),
    );
    assert!(is_scoped(&scoped, window), "the press runs in the window");
    right_press_in(&mut f, window, RowMenuTarget::Module("buck_1".into()));
    let menu = f
        .app
        .ui_state
        .schematic_layout
        .row_menu
        .clone()
        .expect("open");
    assert_eq!(menu.window, Some(window));
    assert!(
        has(&f.app, window, "Delete Module"),
        "painted in the window"
    );
    assert!(!has(&f.app, f.main, "Delete Module"), "not in main");

    f.app.close_overlays_owned_by(window);
    assert!(f.app.ui_state.schematic_layout.row_menu.is_none());
    assert!(!has(&f.app, window, "Delete Module"));
}

#[test]
fn a_layout_row_menu_opened_in_main_paints_in_main_only() {
    let mut f = fixture();
    let main = f.main;
    right_press_in(&mut f, main, RowMenuTarget::NetClass("PWR".into()));
    let menu = f
        .app
        .ui_state
        .schematic_layout
        .row_menu
        .clone()
        .expect("open");
    assert_eq!(menu.window, None);
    assert!(has(&f.app, main, "Drawing Policy"));
    assert!(!has(&f.app, f.window, "Drawing Policy"));
    // Another window's close leaves it.
    f.app.close_overlays_owned_by(f.window);
    assert!(f.app.ui_state.schematic_layout.row_menu.is_some());
}
