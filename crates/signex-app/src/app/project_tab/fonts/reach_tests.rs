//! #3401: Manage project fonts... opens the Project tab of the sheet's
//! project on its Fonts section; a sheet in no project opens nothing.

use std::path::Path;

use super::*;
use crate::app::TabKind;
use crate::app::handlers::menu::export::tests::app_workspace;

#[test]
fn manage_project_fonts_opens_the_fonts_section_of_the_sheets_project() {
    let mut app = app_workspace("/p", &["a_root.snxsch"]);
    let id = app.document_state.projects[0].id;

    let _ = app.open_project_fonts_for(Some(Path::new("/p/a_root.snxsch")));

    let tab = (app.document_state.tabs.get(app.document_state.active_tab)).expect("an active tab");
    assert!(matches!(tab.kind, TabKind::Project(p) if p == id));
    let section = app
        .document_view
        .project_tabs
        .get(&id)
        .map(|tab| tab.section);
    assert_eq!(section, Some(ProjectSection::Fonts));
}

#[test]
fn a_sheet_in_no_project_opens_nothing() {
    let (mut app, _boot) = Signex::new();
    let tabs = app.document_state.tabs.len();

    let _ = app.open_project_fonts_for(Some(Path::new("/nowhere/x.snxsch")));
    let _ = app.open_project_fonts_for(None);
    let _ = app.pick_project_font_for(None);

    assert_eq!(app.document_state.tabs.len(), tabs);
}
