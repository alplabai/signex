//! #3666: the menu bar rows of the layout rules and modules each run the
//! message their canvas or panel row sends: Design ▸ Schematic Layout
//! Rules… opens the ERC dialog on Layout, its Draw Keepout arms the keepout
//! tool, Design ▸ Modules ▸ New Module from Selection makes a module, View ▸
//! Modules opens the panel.

use super::ErcPage;
use super::fixture_tests::{modules, select_parts, sheet_app};
use crate::app::{Message, Tool};
use crate::menu_bar::MenuMessage;
use crate::panels::PanelKind;

#[test]
fn the_menu_bar_rows_reach_the_layout_page_the_tool_the_module_and_the_panel() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = sheet_app(&dir);
    let _ = app.update(Message::Menu(MenuMessage::OpenSchematicLayoutRules));
    assert!(app.ui_state.erc_dialog_open);
    assert_eq!(app.ui_state.schematic_layout.erc_page, ErcPage::Layout);
    assert!(app.ui_state.schematic_layout.page.is_some());
    let _ = app.update(Message::Erc(crate::app::ErcMsg::CloseDialog));

    let _ = app.update(Message::Menu(MenuMessage::DrawSheetKeepout));
    assert_eq!(app.interaction_state.current_tool, Tool::SheetKeepout);

    select_parts(&mut app, &["U1"]);
    let _ = app.update(Message::Menu(MenuMessage::NewModuleFromSelection));
    assert_eq!(modules(&app).len(), 1);

    app.document_view.dock.close_panel(PanelKind::Modules);
    let _ = app.update(Message::Menu(MenuMessage::OpenModulesPanel));
    assert!(app.is_panel_open(PanelKind::Modules));
}

#[test]
fn the_layout_page_needs_a_project() {
    let (mut app, _boot) = crate::app::Signex::new();
    let _ = app.update(Message::Menu(MenuMessage::OpenSchematicLayoutRules));
    assert!(!app.ui_state.erc_dialog_open);
    assert!(app.ui_state.schematic_layout.page.is_none());
}
