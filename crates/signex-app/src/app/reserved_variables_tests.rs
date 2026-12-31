//! #2684, Caner (2026-11-27): a sheet or project variable named `pi` that a
//! file already has keeps its stored value on open and is said in Messages
//! once per open.

use std::collections::BTreeMap;
use std::path::PathBuf;

use signex_types::schematic::SchematicSheet;

use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::path_ops::settle;
use crate::app::{FileMsg, Message, Signex};
use crate::test_scope::OwnLines;

fn pi_table() -> BTreeMap<String, String> {
    BTreeMap::from([
        ("pi".to_string(), "3".to_string()),
        ("GAIN".to_string(), "= 2 * pi".to_string()),
    ])
}

#[test]
fn an_opened_sheet_keeps_its_pi_variable_and_says_so_once() {
    let file = format!("reserved-{}.snxsch", uuid::Uuid::now_v7());
    let needle = format!("{file}: the sheet variable `pi` keeps its value");
    // The open reports the sheet directly, on this thread.
    let caught = OwnLines::begin();
    let (mut app, _task) = Signex::new();
    let sheet = SchematicSheet {
        variables: pi_table(),
        ..SchematicSheet::default()
    };
    app.open_schematic_tab(PathBuf::from(&file), "reserved".into(), sheet);

    assert_eq!(caught.count(&needle), 1);
    let engine = app
        .document_state
        .active_engine()
        .expect("the sheet opened");
    assert_eq!(
        engine.document().variables,
        pi_table(),
        "nothing is dropped"
    );
    assert!(!app.document_state.is_document_dirty(&PathBuf::from(&file)));
}

#[test]
fn a_sheet_with_no_reserved_name_says_nothing() {
    let file = format!("plain-{}.snxsch", uuid::Uuid::now_v7());
    let variables = BTreeMap::from([("PI".to_string(), "3".to_string())]);
    let lines = super::sheet_lines(
        std::path::Path::new(&file),
        &variables,
        &signex_i18n::I18n::en_us(),
    );
    assert!(lines.is_empty(), "{lines:?}");
}

#[test]
fn an_opened_project_keeps_its_pi_parameter_and_says_so_once_per_open() {
    let dir = tempfile::tempdir().expect("tempdir");
    let stem = format!("Reserved{}", uuid::Uuid::now_v7().simple());
    let project_file = dir.path().join(format!("{stem}.snxprj"));
    let mut source = app_workspace(&dir.path().to_string_lossy(), &[]);
    let data = &mut source.document_state.projects[0].data;
    data.name = stem.clone();
    data.parameters = pi_table();
    signex_types::project::write_project(&project_file, data).expect("project file");
    drop(source);

    let needle = format!("{stem}: the parameter pi keeps its value");
    // The open is handled in `update`, run by `settle` on this thread.
    let caught = OwnLines::begin();
    let (mut app, _task) = Signex::new();
    let open = || Message::File(FileMsg::Opened(Some(project_file.clone())));
    settle(&mut app, open());
    assert_eq!(caught.count(&needle), 1);
    let project = (app.document_state.projects.iter())
        .find(|project| project.data.name == stem)
        .expect("the project is loaded");
    assert_eq!(project.data.parameters, pi_table(), "nothing is dropped");

    // Opening it again only shows the project already open: no second line.
    settle(&mut app, open());
    assert_eq!(app.document_state.projects.len(), 1);
    assert_eq!(caught.count(&needle), 1);
}
