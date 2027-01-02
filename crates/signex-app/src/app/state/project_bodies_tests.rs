//! What a sheet's save writes: its bodies or refs to its project's table,
//! and the id of a copy. The project is `/w/foo`.

use std::path::Path;

use signex_engine::Engine;
use signex_types::format::document_id_in_header;
use signex_types::object_id::SequentialIds;
use signex_types::schematic::{LibSymbol, SchematicSheet, Symbol};
use uuid::Uuid;

use super::{RefsOnlySave, SheetForm, body_table_pointer};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::{DocumentState, StepLease};

const SHEET: &str = "/w/foo/a.snxsch";
const PROJECT: &str = "/w/foo/ProjectA.snxprj";

fn body(pin_name_offset: f64) -> LibSymbol {
    serde_json::from_value(serde_json::json!({
        "id": "L:A",
        "pin_name_offset": pin_name_offset,
    }))
    .expect("lib symbol")
}

/// The project open with its sheet, which places one part whose body it holds.
fn docs() -> DocumentState {
    let mut docs = app_workspace("/w/foo", &["a.snxsch"]).document_state;
    let mut sheet = SchematicSheet::default();
    let key = sheet.embed_body(body(0.5)).expect("embed");
    sheet.symbols.push(Symbol {
        uuid: Uuid::from_u128(9),
        lib_id: "L:A".into(),
        body_ref: key,
        reference: "U1".into(),
        ..Default::default()
    });
    hold(&mut docs, sheet);
    docs
}

fn hold(docs: &mut DocumentState, sheet: SchematicSheet) {
    let engine = Engine::new(sheet).expect("the sheet opens");
    docs.engines.insert(SHEET.into(), engine);
}

fn is_project_dirty(docs: &DocumentState) -> bool {
    docs.is_document_dirty(Path::new(PROJECT))
}

/// What a plain save of the sheet may leave to its project.
fn held_bodies(docs: &mut DocumentState, lease: StepLease) -> Option<RefsOnlySave> {
    let sheet = Path::new(SHEET);
    let owner = docs.sheet_bodies_owner(sheet, false).expect("an owner");
    assert_eq!(owner.project_file, Path::new(PROJECT));
    docs.hold_sheet_bodies(sheet, owner, lease)
        .expect("no collision")
}

fn bodies_reach_the_file(docs: &mut DocumentState) {
    let project = &docs.projects[0];
    let id = project.id;
    let refs = project.data.lib_symbols.refs().map(str::to_owned).collect();
    docs.note_project_bodies_on_disk(id, Path::new(PROJECT), refs);
}

#[test]
fn a_pointer_names_the_project_file_up_from_the_sheet() {
    let project = Path::new("/w/p/Proj.snxprj");
    assert_eq!(
        body_table_pointer(Path::new("/w/p/a.snxsch"), project).as_deref(),
        Some("Proj.snxprj")
    );
    assert_eq!(
        body_table_pointer(Path::new("/w/p/sub/deep/b.snxsch"), project).as_deref(),
        Some("../../Proj.snxprj")
    );
    assert_eq!(
        body_table_pointer(Path::new("/w/x/c.snxsch"), project),
        None
    );
}

#[test]
fn a_sheet_writes_refs_only_once_the_project_file_holds_its_bodies() {
    let mut docs = docs();
    assert_eq!(held_bodies(&mut docs, StepLease::Granted), None);
    assert!(is_project_dirty(&docs), "its table took a body");

    // The body is held already, and the file does not have it yet.
    docs.mark_document_clean(Path::new(PROJECT));
    assert_eq!(held_bodies(&mut docs, StepLease::Granted), None);
    assert!(is_project_dirty(&docs), "its next save writes the table");

    bodies_reach_the_file(&mut docs);
    docs.mark_document_clean(Path::new(PROJECT));
    let refs_only = held_bodies(&mut docs, StepLease::Granted).expect("refs only");
    assert_eq!(refs_only.project, docs.projects[0].id);
    assert_eq!(refs_only.pointer, "ProjectA.snxprj");
    assert!(!is_project_dirty(&docs), "nothing changed in it");
}

#[test]
fn a_held_project_file_keeps_its_table_and_the_sheet_its_bodies() {
    let mut docs = docs();
    assert_eq!(held_bodies(&mut docs, StepLease::Held), None);
    assert_eq!(docs.projects[0].data.lib_symbols.refs().count(), 0);
    assert!(!is_project_dirty(&docs));
}

#[test]
fn a_sheet_that_keeps_its_bodies_asks_for_no_project() {
    let sheet = Path::new(SHEET);
    let mut docs = docs();
    assert!(docs.sheet_bodies_owner(sheet, true).is_none(), "a Save As");
    let loose = Path::new("/x/c.snxsch");
    assert!(docs.sheet_bodies_owner(loose, false).is_none());

    let mut missing = docs.engines[sheet].document().clone();
    missing.symbols[0].body_ref = "L:A@other".into();
    hold(&mut docs, missing);
    assert!(
        docs.sheet_bodies_owner(sheet, false).is_none(),
        "a part with no body"
    );
    hold(&mut docs, SchematicSheet::default());
    assert!(docs.sheet_bodies_owner(sheet, false).is_none(), "no body");
}

#[test]
fn only_a_save_as_to_another_file_makes_a_document_of_its_own() {
    let docs = docs();
    let refs_only = || {
        Some(RefsOnlySave {
            project: docs.projects[0].id,
            pointer: "ProjectA.snxprj".into(),
        })
    };
    let form = |to: &str, is_save_as, refs_only| {
        let paths = (Path::new(SHEET), Path::new(to));
        docs.sheet_form(paths, is_save_as, refs_only, &mut SequentialIds::default())
    };
    let id = Uuid::from_u128(1);
    assert_eq!(form("/w/foo/b.snxsch", true, None), SheetForm::Copy(id));
    assert_eq!(
        form("/w/foo/./a.snxsch", true, None),
        SheetForm::AsHeld,
        "another spelling of its own file"
    );
    assert_eq!(form(SHEET, false, None), SheetForm::AsHeld);
    let plain = form(SHEET, false, refs_only());
    assert_eq!(plain.refs_only(), refs_only().as_ref());
}

#[test]
fn a_sheet_is_written_in_its_form() {
    let mut docs = docs();
    held_bodies(&mut docs, StepLease::Granted);
    bodies_reach_the_file(&mut docs);
    let refs_only = held_bodies(&mut docs, StepLease::Granted).expect("refs only");
    let engine = &docs.engines[Path::new(SHEET)];
    let text = |form: &SheetForm| {
        docs.encode_sheet(engine, form, |_| None)
            .expect("it encodes")
    };

    let refs = text(&SheetForm::RefsOnly(refs_only));
    assert!(refs.contains("ProjectA.snxprj"), "{refs}");
    let as_held = text(&SheetForm::AsHeld);
    assert!(!as_held.contains("ProjectA.snxprj"), "{as_held}");

    let id = Uuid::from_u128(5);
    let copy = text(&SheetForm::Copy(id));
    let in_copy = document_id_in_header("snxsch", copy.as_bytes());
    assert_eq!(in_copy.map(|id| id.as_uuid()), Some(id));
    assert_ne!(engine.document().uuid, id, "the open sheet waits");
}

#[test]
fn an_updated_body_makes_the_project_unsaved_only_when_its_table_changes() {
    let mut docs = docs();
    let id = docs.projects[0].id;
    let current = |docs: &DocumentState| {
        let table = &docs.projects[0].data.lib_symbols;
        table.current_ref("L:A").map(str::to_owned)
    };
    let taken = docs.take_updated_body(id, &body(0.75), StepLease::Held);
    assert_eq!(taken, Ok(()));
    assert_eq!(current(&docs), None);
    assert!(!is_project_dirty(&docs));

    let taken = docs.take_updated_body(id, &body(0.75), StepLease::Granted);
    assert_eq!(taken, Ok(()));
    assert!(current(&docs).is_some());
    assert!(is_project_dirty(&docs));

    docs.mark_document_clean(Path::new(PROJECT));
    let taken = docs.take_updated_body(id, &body(0.75), StepLease::Granted);
    assert_eq!(taken, Ok(()));
    assert!(!is_project_dirty(&docs), "it is the current one already");
}
