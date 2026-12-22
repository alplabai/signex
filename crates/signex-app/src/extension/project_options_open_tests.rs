//! #3902: an extension opens Project Options at a section it added, and at
//! no other: another extension's section and a key nobody added open
//! nothing. Opening changes nothing in the project and saves nothing.

use crate::app::{ProjectId, ProjectSection, Signex, app_workspace};
use crate::extension::test_project_data::{STEP_TITLE, planners};
use crate::extension::{ExtensionId, project_options_request};

fn app() -> (Signex, ProjectId) {
    let dir = std::env::temp_dir().join(format!("signex-prj-open-{}", uuid::Uuid::now_v7()));
    let app = app_workspace(&dir.to_string_lossy(), &["a.snxsch"]);
    let app = app.with_extensions(planners());
    let id = app.document_state.projects[0].id;
    (app, id)
}

fn first() -> ExtensionId {
    ExtensionId::new("first").expect("a valid name")
}

/// Is the project's Project tab the front tab?
fn project_tab_in_front(app: &Signex, id: ProjectId) -> bool {
    let docs = &app.document_state;
    docs.tabs
        .get(docs.active_tab)
        .and_then(|tab| tab.kind.as_project())
        == Some(id)
}

fn shown_section(app: &Signex, id: ProjectId) -> Option<ProjectSection> {
    app.document_view
        .project_tabs
        .get(&id)
        .map(|tab| tab.section)
}

fn dirty(app: &Signex) -> bool {
    let path = &app.document_state.projects[0].path;
    app.document_state.is_document_dirty(path)
}

fn encoded(app: &Signex) -> Vec<u8> {
    signex_types::project::encode_project(&app.document_state.projects[0].data).expect("encodes")
}

#[test]
fn the_request_opens_project_options_at_the_extensions_own_section() {
    let (mut app, id) = app();
    let before = encoded(&app);
    assert!(!project_tab_in_front(&app, id));

    let _ = app.update(project_options_request(&first(), "ext.first.options"));

    assert!(project_tab_in_front(&app, id), "Project Options opened");
    assert_eq!(
        shown_section(&app, id),
        Some(ProjectSection::Extension {
            key: "ext.first.options",
            title: STEP_TITLE,
        }),
        "at the extension's section"
    );
    assert_eq!(encoded(&app), before, "nothing in the project changed");
    assert!(!dirty(&app), "nothing to save");
    assert!(
        !app.document_state
            .document_saves
            .is_saving(&app.document_state.projects[0].path),
        "nothing saved"
    );
}

#[test]
fn the_request_cannot_open_another_extensions_section() {
    let (mut app, id) = app();
    let front = app.document_state.active_tab;
    let tabs = app.document_state.tabs.len();

    let _ = app.update(project_options_request(&first(), "ext.second.options"));

    assert!(!project_tab_in_front(&app, id), "nothing opened");
    assert_eq!(app.document_state.active_tab, front);
    assert_eq!(app.document_state.tabs.len(), tabs, "no tab added");
}

#[test]
fn with_project_options_open_another_extensions_section_is_not_selected() {
    let (mut app, id) = app();
    app.open_project_tab(0);
    let shown = shown_section(&app, id);

    let _ = app.update(project_options_request(&first(), "ext.second.options"));
    assert_eq!(shown_section(&app, id), shown, "the section shown stays");

    let _ = app.update(project_options_request(&first(), "ext.first.nothing"));
    assert_eq!(
        shown_section(&app, id),
        shown,
        "a key the extension did not add opens nothing"
    );
}
