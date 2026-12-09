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

/// Press Esc in `window`: the key event, as the subscription forwards it.
fn press_esc_in(f: &mut Fixture, window: iced::window::Id) {
    use iced::keyboard::{self, Key, key};
    let esc = Key::Named(key::Named::Escape);
    let event = iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key: esc.clone(),
        modified_key: esc,
        physical_key: key::Physical::Code(key::Code::Escape),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::empty(),
        text: None,
        repeat: false,
    });
    let ignored = iced::event::Status::Ignored;
    let message = crate::app::dispatch::input::forwarded_key(event, ignored, window);
    let _ = f.app.update(message.expect("forwarded"));
}

/// Arm Wire and select the wire of the undocked window's sheet.
fn arm_wire_and_select(f: &mut Fixture) {
    f.app.interaction_state.current_tool = crate::app::Tool::Wire;
    let slot = f.app.interaction_state.canvases.get_mut(&f.window).unwrap();
    slot.selected = vec![SelectedItem::new(wire_id(), SelectedKind::Wire)];
}

/// #3705: Esc in the undocked window closes the row menu it shows and does
/// nothing else; the next Esc does what Esc does with no menu open.
#[test]
fn esc_in_an_undocked_window_closes_its_layout_row_menu_and_nothing_else() {
    let mut f = fixture();
    let window = f.window;
    right_press_in(&mut f, window, RowMenuTarget::Module("buck_1".into()));
    assert!(f.app.ui_state.schematic_layout.row_menu.is_some());
    arm_wire_and_select(&mut f);

    press_esc_in(&mut f, window);
    assert!(f.app.ui_state.schematic_layout.row_menu.is_none());
    assert!(!has(&f.app, window, "Delete Module"));
    let interaction = &f.app.interaction_state;
    assert_eq!(interaction.current_tool, crate::app::Tool::Wire);
    assert_eq!(
        interaction.canvas_for_window(window).selected,
        vec![SelectedItem::new(wire_id(), SelectedKind::Wire)]
    );
    assert!(f.app.ui_state.windows.contains_key(&window));

    press_esc_in(&mut f, window);
    assert_eq!(
        f.app.interaction_state.current_tool,
        crate::app::Tool::Select
    );
}

/// A row menu the main window shows does not take the undocked window's Esc.
#[test]
fn esc_in_an_undocked_window_passes_by_mains_layout_row_menu() {
    let mut f = fixture();
    let (main, window) = (f.main, f.window);
    right_press_in(&mut f, main, RowMenuTarget::Module("buck_1".into()));
    arm_wire_and_select(&mut f);
    press_esc_in(&mut f, window);
    assert_eq!(
        f.app.interaction_state.current_tool,
        crate::app::Tool::Select
    );
}
