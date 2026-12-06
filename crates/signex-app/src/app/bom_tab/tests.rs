//! The BOM Studio tab (#2793): one per project, titled by its project, and
//! opened from the menu, the panel row and the Variant Manager.

use super::open::bom_studio_title;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex, TabKind};
use crate::menu_bar::MenuMessage;
use crate::panels::PanelKind;

fn workspace() -> (Signex, ProjectId) {
    let mut app = app_workspace("/work/dcdc", &["top.snxsch"]);
    let id = app.document_state.projects[0].id;
    app.document_state.active_project = Some(id);
    (app, id)
}

fn bom_tabs(app: &Signex, id: ProjectId) -> usize {
    app.document_state
        .tabs
        .iter()
        .filter(|tab| tab.kind.as_bom_studio() == Some(id))
        .count()
}

fn shows_bom_studio(app: &Signex, id: ProjectId) -> bool {
    let docs = &app.document_state;
    docs.tabs
        .get(docs.active_tab)
        .is_some_and(|tab| tab.kind.as_bom_studio() == Some(id))
}

#[test]
fn the_tools_reports_row_opens_the_tab() {
    let (mut app, id) = workspace();
    let _ = app.update(Message::Menu(MenuMessage::OpenBomStudio));
    assert_eq!(bom_tabs(&app, id), 1);
    assert!(shows_bom_studio(&app, id));
    assert!(app.document_view.bom_preview.is_none(), "not the dialog");
}

#[test]
fn the_export_row_still_opens_the_template_dialog() {
    let (mut app, id) = workspace();
    let _ = app.update(Message::Menu(MenuMessage::ExportBom));
    assert_eq!(bom_tabs(&app, id), 0);
}

#[test]
fn the_panel_row_opens_the_tab_and_docks_nothing() {
    let (mut app, id) = workspace();
    let _ = app.show_panel(PanelKind::BomStudio);
    assert!(shows_bom_studio(&app, id));
    assert!(
        app.document_view
            .dock
            .locate(PanelKind::BomStudio)
            .is_none()
    );
}

#[test]
fn the_variant_manager_opens_the_tab_with_its_variant() {
    let (mut app, id) = workspace();
    let _ = app.open_bom_studio_with_variant(id, Some("Lite".into()));
    assert!(shows_bom_studio(&app, id));
    assert_eq!(
        app.document_view.bom_studio_tabs[&id].variant.as_deref(),
        Some("Lite")
    );
    let _ = app.open_bom_studio_with_variant(id, None);
    assert_eq!(app.document_view.bom_studio_tabs[&id].variant, None);
    assert_eq!(bom_tabs(&app, id), 1);
}

#[test]
fn a_second_open_focuses_the_one_tab_of_the_project() {
    let (mut app, id) = workspace();
    let _ = app.open_bom_studio_tab(id);
    let _ = app.open_bom_studio_tab(id);
    let _ = app.update(Message::Menu(MenuMessage::OpenBomStudio));
    assert_eq!(bom_tabs(&app, id), 1);
    assert!(shows_bom_studio(&app, id));
}

#[test]
fn with_no_project_open_nothing_opens() {
    let (mut app, _) = Signex::new();
    let _ = app.open_bom_studio_for_active_project();
    assert!(app.document_state.tabs.is_empty());
}

#[test]
fn the_title_is_the_project_then_bom_or_bom_studio_without_one() {
    let (mut app, id) = workspace();
    let _ = app.open_bom_studio_tab(id);
    let tab = &app.document_state.tabs[app.document_state.active_tab];
    assert_eq!(tab.title, "ProjectA — BOM");
    assert_eq!(
        bom_studio_title(&app.ui_state.i18n, app.document_state.project_by_id(id)),
        "ProjectA — BOM"
    );
    assert_eq!(bom_studio_title(&app.ui_state.i18n, None), "BOM Studio");
}

#[test]
fn it_is_a_page_tab_of_the_main_window_only() {
    let (mut app, id) = workspace();
    assert!(TabKind::BomStudio(id).is_project_page());
    let _ = app.open_bom_studio_tab(id);
    assert_eq!(app.bom_studio_tab_in_window(true), Some(id));
    assert_eq!(app.bom_studio_tab_in_window(false), None);
    let _ = app.view_bom_studio_tab(id);
}
