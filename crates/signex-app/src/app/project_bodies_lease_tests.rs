//! #3076: the project's library symbol body table is part of its project
//! file, so a held project file keeps it as it is. A sheet save embeds its
//! bodies instead of holding them in the table, and an Update of every
//! placement leaves the table's current body alone; the project stays clean
//! and its file on disk is as it was. Released, both change the table.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use signex_types::project::write_project;
use signex_types::schematic::{LibSymbol, SchematicSheet, Symbol};

use crate::app::document_lease::LeaseHook;
use crate::app::document_lease::tests::{LeaseBook, hold, holder_host, release};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::{RefsOnlySave, StepLease};
use crate::app::{DocumentState, Signex};
use crate::extension::EditKind;

struct Rig {
    app: Signex,
    book: Arc<Mutex<LeaseBook>>,
    sheet: PathBuf,
    body: LibSymbol,
    _dir: tempfile::TempDir,
}

fn body(pin_name_offset: f64) -> LibSymbol {
    serde_json::from_value(serde_json::json!({
        "id": "L:A",
        "pin_name_offset": pin_name_offset,
    }))
    .expect("lib symbol")
}

/// A project over a project file on disk with an open sheet `a.snxsch`
/// placing one part whose body the sheet holds; the project file held.
fn rig() -> Rig {
    let dir = tempfile::tempdir().expect("a folder");
    let (host, book) = holder_host();
    let app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    let mut app = app.with_extensions(host);
    let project = &app.document_state.projects[0];
    write_project(&project.path, &project.data).expect("the project file");
    hold(&book, &project.path);
    let mut doc = SchematicSheet::default();
    let key = doc.embed_body(body(0.5)).expect("embed");
    doc.symbols.push(Symbol {
        uuid: uuid::Uuid::now_v7(),
        lib_id: "L:A".into(),
        body_ref: key,
        reference: "U1".into(),
        ..Default::default()
    });
    let sheet = dir.path().join("a.snxsch");
    let engine = signex_engine::Engine::new_with_path(doc, Some(sheet.clone())).expect("engine");
    app.document_state.engines.insert(sheet.clone(), engine);
    Rig {
        app,
        book,
        sheet,
        body: body(0.75),
        _dir: dir,
    }
}

fn project_path(app: &Signex) -> PathBuf {
    app.document_state.projects[0].path.clone()
}

fn on_disk(path: &Path) -> Vec<u8> {
    std::fs::read(path).expect("the project file")
}

fn dirty(app: &Signex) -> bool {
    app.document_state.is_document_dirty(&project_path(app))
}

fn table_refs(app: &Signex) -> usize {
    app.document_state.projects[0]
        .data
        .lib_symbols
        .refs()
        .count()
}

/// How often the hook was asked about the project file.
fn asked_about_project(app: &Signex, book: &Arc<Mutex<LeaseBook>>) -> usize {
    let path = project_path(app);
    let book = book.lock().expect("the book");
    book.asked
        .iter()
        .filter(|(asked, _)| *asked == path)
        .count()
}

/// What a save of `sheet` leaves to its project, the app's own hook asked.
fn bodies_of_save(app: &mut Signex, sheet: &Path) -> Option<RefsOnlySave> {
    let hook = LeaseHook::new(&app.extensions, &app.library, &app.ui_state.i18n);
    let lease = |docs: &DocumentState, path: &Path| {
        StepLease::of((hook.lease_refusal_line(docs, path, EditKind::Edit)).is_none())
    };
    (app.document_state
        .bodies_of_sheet_save(sheet, false, &lease))
    .expect("no collision")
}

#[test]
fn a_held_project_file_keeps_a_saved_sheets_bodies_out_of_its_table() {
    let Rig {
        mut app,
        book,
        sheet,
        _dir,
        ..
    } = rig();
    let before = on_disk(&project_path(&app));
    let asked = asked_about_project(&app, &book);
    assert!(
        bodies_of_save(&mut app, &sheet).is_none(),
        "the sheet embeds"
    );
    assert_eq!(
        asked_about_project(&app, &book),
        asked + 1,
        "it passed every earlier return and stopped at the guard"
    );
    assert_eq!(table_refs(&app), 0, "the table is as it was");
    assert!(!dirty(&app), "the project stays clean");
    assert_eq!(on_disk(&project_path(&app)), before);

    release(&book);
    bodies_of_save(&mut app, &sheet);
    assert_eq!(table_refs(&app), 1, "released, the save holds the body");
    // The table is what the hoist makes of the sheet: hoisting it again
    // changes nothing, and the file on disk does not hold it yet.
    let id = app.document_state.projects[0].id;
    let again = app
        .document_state
        .hoist_sheet_bodies(id, &sheet, "a.snxsch");
    let nothing_new = crate::app::state::Hoisted {
        added: 0,
        on_disk: false,
    };
    assert_eq!(again, Some(Ok(nothing_new)));
    assert_eq!(table_refs(&app), 1, "the released save hoisted the body");
    assert!(dirty(&app), "and marks the project unsaved");
}

#[test]
fn a_held_project_file_keeps_its_current_body_on_an_update() {
    let Rig {
        mut app,
        book,
        sheet,
        body,
        _dir,
    } = rig();
    let before = on_disk(&project_path(&app));
    let current = |app: &Signex| {
        let table = &app.document_state.projects[0].data.lib_symbols;
        table.current_ref("L:A").map(str::to_owned)
    };
    app.adopt_into_project_table(&sheet, &body);
    assert_eq!(current(&app), None, "the table is as it was");
    assert!(!dirty(&app), "the project stays clean");
    assert_eq!(on_disk(&project_path(&app)), before);

    release(&book);
    app.adopt_into_project_table(&sheet, &body);
    assert!(current(&app).is_some(), "released, the body is adopted");
    assert!(dirty(&app), "and marks the project unsaved");
}
