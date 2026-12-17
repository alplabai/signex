//! #1248 / #1249 - a planned tool must not be remembered as its group's
//! last tool, and no dispatch path may place anything for it. No tool is
//! planned now: Reuse Block went live with #3512
//! (`app/snippets_panel/reuse_block_tests.rs`) and Device Sheet Symbol with
//! #3511 (`app/device_sheet/tests.rs`), so these tests pin that both open
//! their picker on every path and are remembered. Net Parameters, the tool
//! #1248 was about, is live since #1489; its own tests are in
//! `tests/regression/schematic_directives.rs`.

use super::super::super::*;
use crate::active_bar::{ActiveBarAction, ActiveBarMsg};
use crate::app::command::CommandArgs;
use crate::keymap::AppCommandId;
use signex_types::schematic::SchematicSheet;

/// The app is boxed (`Signex::new_boxed`, #2325): `every_path` holds three
/// at once, and three apps by value overflow the 1 MB stack of a Windows
/// test thread.
fn app_with_empty_sheet() -> Box<Signex> {
    let path = std::path::PathBuf::from("param-set-unit.snxsch");
    let sheet = SchematicSheet {
        paper_size: "A4".to_string(),
        ..Default::default()
    };
    let engine = signex_engine::Engine::new(sheet).expect("engine");
    let (mut app, _task) = Signex::new_boxed();
    app.document_state.engines.insert(path.clone(), engine);
    app.document_state.tabs.push(TabInfo {
        title: "param-set-unit".to_string(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(path);
    app
}

/// `action` through the Active Bar, the context menu and the palette/keymap
/// command path, each on a fresh sheet.
fn every_path(action: ActiveBarAction, id: &AppCommandId) -> [(Box<Signex>, &'static str); 3] {
    let mut by_bar = app_with_empty_sheet();
    let _ = by_bar.update(Message::ActiveBar(ActiveBarMsg::Action(action)));
    let mut by_menu = app_with_empty_sheet();
    let _ = by_menu.update(Message::ContextMenu(ContextMenuMsg::Action(
        ContextAction::Command {
            id: id.clone(),
            project: None,
        },
    )));
    let mut by_palette = app_with_empty_sheet();
    let _ = by_palette.dispatch_command(id, CommandArgs::none(), None);
    [
        (by_bar, "active bar"),
        (by_menu, "context menu"),
        (by_palette, "palette/keymap"),
    ]
}

/// #3512: Reuse Block left the planned set. Every path that named it now
/// opens its picker, and it is remembered as the sheet group's last tool.
#[test]
fn reuse_block_is_live_on_every_path() {
    let id = AppCommandId::new("place_reuse_block").unwrap();
    assert_eq!(
        crate::app::command::active_bar::action_for_id(id.as_str()),
        Some(ActiveBarAction::PlaceReuseBlock)
    );
    assert!(!crate::active_bar::is_planned(
        &ActiveBarAction::PlaceReuseBlock
    ));
    for (app, label) in every_path(ActiveBarAction::PlaceReuseBlock, &id) {
        assert!(app.ui_state.snippets.picker.is_some(), "{label}: picker");
        assert_eq!(
            app.interaction_state.last_tool.get("sheet"),
            Some(&ActiveBarAction::PlaceReuseBlock),
            "{label}"
        );
    }
}

/// #3511: Device Sheet Symbol left the planned set. Every path that named
/// it now opens its picker, and it is remembered as the sheet group's last
/// tool.
#[test]
fn device_sheet_symbol_is_live_on_every_path() {
    let id = AppCommandId::new("place_device_sheet_symbol").unwrap();
    assert_eq!(
        crate::app::command::active_bar::action_for_id(id.as_str()),
        Some(ActiveBarAction::PlaceDeviceSheetSymbol)
    );
    assert!(!crate::active_bar::is_planned(
        &ActiveBarAction::PlaceDeviceSheetSymbol
    ));
    for (app, label) in every_path(ActiveBarAction::PlaceDeviceSheetSymbol, &id) {
        assert!(
            app.ui_state.device_sheet.picker.is_some(),
            "{label}: picker"
        );
        assert_eq!(
            app.interaction_state.last_tool.get("sheet"),
            Some(&ActiveBarAction::PlaceDeviceSheetSymbol),
            "{label}"
        );
    }
}

#[test]
fn net_parameters_is_live_and_recorded_with_the_directives() {
    let mut app = app_with_empty_sheet();
    assert!(!crate::active_bar::is_planned(
        &ActiveBarAction::PlaceParameterSet
    ));
    let _ = app.update(Message::ActiveBar(ActiveBarMsg::Action(
        ActiveBarAction::PlaceParameterSet,
    )));
    assert_eq!(app.interaction_state.current_tool, Tool::NetParameters);
    assert_eq!(
        app.interaction_state.last_tool.get("directives"),
        Some(&ActiveBarAction::PlaceParameterSet)
    );
}

#[test]
fn other_directives_still_recorded() {
    let mut app = app_with_empty_sheet();
    let _ = app.update(Message::ActiveBar(ActiveBarMsg::Action(
        ActiveBarAction::PlaceNoERC,
    )));
    assert_eq!(
        app.interaction_state.last_tool.get("directives"),
        Some(&ActiveBarAction::PlaceNoERC)
    );
}
