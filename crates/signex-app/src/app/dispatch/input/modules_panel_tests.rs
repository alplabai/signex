//! #3666: F2 over the Modules panel opens the picked module's title for
//! typing, as Rename… does; elsewhere F2 stays the keymap's.

use super::*;
use crate::app::EditMsg;
use crate::app::schematic_layout::ModulesMsg;
use keyboard::key::Named;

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

fn f2_message(app: &Signex) -> Option<Message> {
    let main = app.ui_state.main_window_id.expect("main window");
    app.route_key(main, &press(keyboard::Key::Named(Named::F2)))
}

fn app_over_the_panel(inside: bool, picked: Option<&str>) -> Signex {
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    app.document_view
        .dock
        .show_panel(crate::panels::PanelKind::Modules);
    let state = &mut app.ui_state.schematic_layout.modules;
    state.pointer_inside = inside;
    state.picked = picked.map(str::to_string);
    app
}

#[test]
fn f2_over_the_modules_panel_renames_the_picked_module() {
    let app = app_over_the_panel(true, Some("buck_1"));
    assert!(matches!(
        f2_message(&app),
        Some(Message::Edit(EditMsg::Modules(ModulesMsg::RenameStarted(id)))) if id == "buck_1"
    ));
}

#[test]
fn f2_elsewhere_or_with_no_module_picked_is_not_the_panel_s() {
    for app in [
        app_over_the_panel(false, Some("buck_1")),
        app_over_the_panel(true, None),
    ] {
        assert!(!matches!(
            f2_message(&app),
            Some(Message::Edit(EditMsg::Modules(_)))
        ));
    }
}
