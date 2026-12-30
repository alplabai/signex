//! #4285: a sheet save that moves the sheet's library symbol bodies into its
//! project's body table (#2212) changes the project, so the save lists both
//! documents; a later save with no body new to the table leaves the project
//! as it is and lists the sheet alone.

use std::path::{Path, PathBuf};

use serde_json::json;
use signex_types::schematic::{LibSymbol, SchematicSheet, Symbol};

use super::{Input, app_in, ask_with_task, line, sheet_entry};
use crate::app::Signex;
use crate::app::agent::changed_between;
use crate::app::handlers::editing_commands::net_color_driver as fixture;

/// [`app_in`] with a third project sheet `c.snxsch` open and saved, whose one
/// part draws with a body the sheet embeds; nothing is written to the
/// project file. The sheet's path.
fn app_with_a_sheet_body(dir: &Path) -> (Signex, PathBuf) {
    let mut app = app_in(dir);
    let body: LibSymbol = serde_json::from_value(json!({"id": "L:A"})).expect("a library symbol");
    let mut sheet = SchematicSheet {
        uuid: uuid::Uuid::from_u128(4285),
        ..Default::default()
    };
    let key = sheet.embed_body(body).expect("embed");
    sheet.symbols.push(Symbol {
        uuid: uuid::Uuid::from_u128(4286),
        lib_id: "L:A".into(),
        body_ref: key,
        reference: "U1".into(),
        ..Default::default()
    });
    app.document_state.projects[0]
        .data
        .sheets
        .push(sheet_entry("c"));
    let path = dir.join("c.snxsch");
    fixture::add_sheet_with(&mut app, &path, sheet);
    app.document_state.mark_document_clean(&path);
    crate::test_adapter::saves_to_disk(&mut app);
    (app, path)
}

/// Give the sheet at `path` an unsaved edit, save it over the channel, run
/// the write to its end, and list what the whole save changed, as the
/// headless runner reads a command's `changed`.
fn edit_and_save(app: &mut Signex, path: &Path) -> Vec<String> {
    app.document_state.mark_document_dirty(path);
    let before = app.change_snapshot();
    let args = json!({"document": path.display().to_string()});
    let request = line(app, "save_document", args);
    let (reply, task) = ask_with_task(app, Input::Line(request));
    assert_eq!(reply["status"], "ran", "{reply}");
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the save settled");
    assert!(
        !app.document_state.is_document_dirty(path),
        "it was written"
    );
    changed_between(&before, &app.change_snapshot())
}

fn project_path(app: &Signex) -> PathBuf {
    app.document_state.projects[0].path.clone()
}

#[test]
fn a_save_that_moves_the_sheets_bodies_into_the_project_lists_both() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, sheet) = app_with_a_sheet_body(dir.path());
    let project = project_path(&app);
    assert!(app.document_state.projects[0].data.lib_symbols.is_empty());

    let changed = edit_and_save(&mut app, &sheet);

    assert!(
        !app.document_state.projects[0].data.lib_symbols.is_empty(),
        "the save held the body in the project's table"
    );
    assert!(app.document_state.is_document_dirty(&project));
    let mut expected = vec![project.display().to_string(), sheet.display().to_string()];
    expected.sort();
    assert_eq!(changed, expected);
}

#[test]
fn a_second_save_with_no_new_body_leaves_the_unsaved_project_out() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, sheet) = app_with_a_sheet_body(dir.path());
    let project = project_path(&app);
    edit_and_save(&mut app, &sheet);
    assert!(
        app.document_state.is_document_dirty(&project),
        "not saved yet"
    );
    let revision = app.document_state.document_revision(&project);

    let changed = edit_and_save(&mut app, &sheet);

    assert_eq!(
        app.document_state.document_revision(&project),
        revision,
        "nothing of the project changed"
    );
    assert!(
        app.document_state.is_document_dirty(&project),
        "still unsaved"
    );
    assert_eq!(changed, [sheet.display().to_string()]);
}
