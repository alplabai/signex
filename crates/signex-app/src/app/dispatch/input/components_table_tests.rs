//! The Components table takes the arrow keys while the pointer is over it,
//! and the place key is the key the profile binds to `placement_accept`
//! (docs/DECISIONS.md, 2026-11-29, #3199).

use super::*;
use crate::keymap::ShortcutProfileSet;
use crate::library::LibraryMessage;
use crate::library::messages::ComponentsTableMsg;
use crate::panels::components_panel::table::NavKey;
use keyboard::key::Named;

fn app_with_pointer_inside(inside: bool) -> Signex {
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    app.library.components_panel.table.pointer_inside = inside;
    app.document_view
        .dock
        .show_panel(crate::panels::PanelKind::Components);
    app
}

/// A closed panel never sent the table's pointer exit: its stale hover must
/// not keep the arrows from the canvas.
#[test]
fn arrows_stay_the_keymaps_once_the_panel_is_closed_while_hovered() {
    let mut app = app_with_pointer_inside(true);
    let _ = app
        .document_view
        .dock
        .close_panel(crate::panels::PanelKind::Components);
    assert!(app.library.components_panel.table.pointer_inside);
    assert_eq!(table_message(&app, Named::ArrowDown), None);
}

fn use_built_in(app: &mut Signex, id: &str) {
    let mut set = ShortcutProfileSet::built_ins().expect("built-ins parse");
    set.set_active_profile(id).expect("built-in exists");
    app.ui_state.active_keymap = std::sync::Arc::new(set.compile_active());
}

fn press(key: keyboard::Key) -> keyboard::Event {
    keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::default(),
        text: None,
        repeat: false,
    }
}

fn table_message(app: &Signex, key: Named) -> Option<ComponentsTableMsg> {
    let main = app.ui_state.main_window_id.expect("main window");
    match app.route_key(main, &press(keyboard::Key::Named(key))) {
        Some(Message::Library(LibraryMessage::ComponentsTable(msg))) => Some(msg),
        _ => None,
    }
}

#[test]
fn arrows_move_the_table_highlight_while_the_pointer_is_over_it() {
    let app = app_with_pointer_inside(true);
    for (key, nav) in [
        (Named::ArrowUp, NavKey::Up),
        (Named::ArrowDown, NavKey::Down),
        (Named::ArrowLeft, NavKey::Left),
        (Named::ArrowRight, NavKey::Right),
    ] {
        assert_eq!(
            table_message(&app, key),
            Some(ComponentsTableMsg::NavKeyPressed(nav))
        );
    }
}

/// Old: the arrows were the keymap's everywhere. New: only over the table.
#[test]
fn arrows_stay_the_keymaps_while_the_pointer_is_elsewhere() {
    let app = app_with_pointer_inside(false);
    assert_eq!(table_message(&app, Named::ArrowDown), None);
}

#[test]
fn an_open_popover_keeps_the_arrows() {
    let mut app = app_with_pointer_inside(true);
    app.library.components_panel.table.popover =
        Some(crate::panels::components_panel::table::TablePopover::Columns);
    assert_eq!(table_message(&app, Named::ArrowDown), None);
}

/// With nothing highlighted the place key is not the table's.
#[test]
fn the_place_key_needs_a_highlighted_line() {
    let mut app = app_with_pointer_inside(true);
    use_built_in(&mut app, "signex_standard");
    assert_eq!(table_message(&app, Named::Enter), None);
}

/// The same stroke the row menu shows beside Place: Enter in the standard
/// profile, none in the classic one.
#[test]
fn the_place_key_is_the_one_the_profile_binds_to_placement_accept() {
    let (mut app, _boot) = Signex::new();
    let enter = keyboard::Key::Named(Named::Enter);
    let physical = keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified);
    use_built_in(&mut app, "signex_standard");
    assert!(app.is_place_key(&enter, physical, keyboard::Modifiers::default()));
    use_built_in(&mut app, "classic");
    assert!(!app.is_place_key(&enter, physical, keyboard::Modifiers::default()));
}

/// Pointer over the table: the table claims Up and Down.
#[test]
fn pointer_over_the_table_means_the_table_claims_up_and_down() {
    let app = app_with_pointer_inside(true);
    for (key, nav) in [
        (Named::ArrowUp, NavKey::Up),
        (Named::ArrowDown, NavKey::Down),
    ] {
        assert_eq!(
            table_message(&app, key),
            Some(ComponentsTableMsg::NavKeyPressed(nav))
        );
    }
}

/// Pointer over the canvas (not the table): the arrow is the keymap's, the
/// stroke that nudges a selection.
#[test]
fn pointer_over_the_canvas_means_the_keymap_gets_the_arrow() {
    let app = app_with_pointer_inside(false);
    let main = app.ui_state.main_window_id.expect("main window");
    for key in [
        Named::ArrowUp,
        Named::ArrowDown,
        Named::ArrowLeft,
        Named::ArrowRight,
    ] {
        let routed = app.route_key(main, &press(keyboard::Key::Named(key)));
        assert!(
            matches!(routed, Some(Message::Ui(UiMsg::KeymapStroke { .. }))),
            "{key:?}: {routed:?}"
        );
    }
}

/// A focused text input captures its arrows, so the keyboard subscription
/// never forwards them: the table cannot claim them from a field.
#[test]
fn a_focused_text_field_keeps_its_arrows() {
    let app = app_with_pointer_inside(true);
    let main = app.ui_state.main_window_id.expect("main window");
    let arrow = || iced::Event::Keyboard(press(keyboard::Key::Named(Named::ArrowDown)));
    assert!(forwarded_key(arrow(), iced::event::Status::Captured, main).is_none());
    // Uncaptured, the same event reaches the table's claim.
    assert!(matches!(
        forwarded_key(arrow(), iced::event::Status::Ignored, main),
        Some(Message::Input(InputMsg::KeyInput { .. }))
    ));
}
