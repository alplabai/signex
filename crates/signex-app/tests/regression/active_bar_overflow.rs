//! #4183 — the schematic bar's overflow menu: its more button opens it, a
//! row of a hidden tool opens that tool's dropdown in its place, and a pick
//! there arms the tool and closes every menu, as on the bar.

use signex_app::active_bar::{ActiveBarAction, ActiveBarMenu, ActiveBarMsg};
use signex_app::app::{Message, Signex, TabInfo, TabKind, Tool};
use signex_types::schematic::SchematicSheet;
use std::path::PathBuf;

fn app_with_sheet() -> Signex {
    let path = PathBuf::from("overflow.snxsch");
    let sheet = SchematicSheet {
        paper_size: "A4".to_string(),
        ..Default::default()
    };
    let engine = signex_engine::Engine::new(sheet).expect("engine");
    let (mut app, _initial_task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    app.document_state.engines.insert(path.clone(), engine);
    app.document_state.tabs.push(TabInfo {
        title: "overflow".to_string(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(path);
    app
}

fn bar(app: &mut Signex, msg: ActiveBarMsg) {
    let _ = app.update(Message::ActiveBar(msg));
}

#[test]
fn a_hidden_tools_row_opens_its_dropdown_and_its_pick_arms_the_tool() {
    let mut app = app_with_sheet();
    bar(&mut app, ActiveBarMsg::ToggleMenu(ActiveBarMenu::More(1)));
    assert_eq!(
        app.interaction_state.active_bar_menu,
        Some(ActiveBarMenu::More(1))
    );
    // The Wiring row opens the Wiring button's dropdown.
    bar(&mut app, ActiveBarMsg::ToggleMenu(ActiveBarMenu::Wiring));
    assert_eq!(
        app.interaction_state.active_bar_menu,
        Some(ActiveBarMenu::Wiring)
    );
    bar(&mut app, ActiveBarMsg::Action(ActiveBarAction::DrawBus));
    assert_eq!(app.interaction_state.current_tool, Tool::Bus);
    assert_eq!(app.interaction_state.active_bar_menu, None);
}
