//! `save_refused` says that a save of a document to the place it is at will be
//! refused, and why. Each answer is held to the real save, and where the edit
//! matters to a real edit: `read_only`, `editable` and `save_refused` say
//! three different things.

use std::path::{Path, PathBuf};

use serde_json::Value;
use signex_types::format::{BodyStorage, SnxSchematic};
use signex_types::project::ProjectLibSymbols;
use signex_types::schematic::SchematicSheet;

use super::read_only::{WITH_FILE, holders, refuses_edit};
use super::status::{make_read_only, park_board};
use super::{Doc, World, save_all_failure, settle_task};
use crate::app::command::queries::tests::answer;
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::extension::EditKind;
use crate::library::server_gate_tests::{mount_local_library, mount_server_library};
use crate::library::state::LibraryState;

/// The name of the library whose folder holds the symbol and the footprint of
/// a [`World`].
const LIBRARY: &str = "lib.snxlib";

/// The row of the list whose file is `path`.
fn listed(world: &mut World, path: &Path) -> Value {
    let path = path.display().to_string();
    let list = answer(&mut world.app, "list_documents", &[]);
    let documents = list["documents"].as_array().expect("documents").iter();
    let mut rows = documents.filter(|row| row["path"] == path.as_str());
    rows.next().expect("the document is listed").clone()
}

/// What both queries say of the save of `doc`: the cause, or `None`.
fn cause_of(world: &mut World, doc: Doc) -> Option<String> {
    let path = world.path(doc);
    let row = listed(world, &path);
    let held = holders(world, doc);
    let said = row.get("save_refused").expect("the list always says it");
    assert_eq!(Some(said), held.get("save_refused"), "{doc:?}: {held}");
    if said.is_null() {
        return None;
    }
    let reason = said["reason"].as_str().unwrap_or_default();
    assert!(!reason.is_empty(), "{doc:?}: {said}");
    let folder = world.dir.path().display().to_string();
    assert!(!reason.contains(&folder), "{doc:?} names a path: {reason}");
    Some(said["cause"].as_str().expect("a cause").to_string())
}

/// Hold `doc` to one row of the table: what the two queries say, then what a
/// real edit and a real save do.
fn assert_row(world: &mut World, doc: Doc, read_only: bool, cause: Option<&str>) {
    let path = world.path(doc);
    assert_eq!(listed(world, &path)["read_only"], read_only, "{doc:?}");
    assert_eq!(holders(world, doc)["editable"], !read_only, "{doc:?}");
    assert_eq!(cause_of(world, doc).as_deref(), cause, "{doc:?}");
    assert_eq!(refuses_edit(world, doc), read_only, "{doc:?}: the edit");
    assert_save(world, doc, cause.is_some());
}

/// A real save of `doc`, on its own, is refused or starts its write.
fn assert_save(world: &mut World, doc: Doc, is_refused: bool) {
    crate::test_adapter::saves_to_disk(&mut world.app);
    let path = world.path(doc);
    world.app.document_state.mark_document_dirty(&path);
    let failure = save_all_failure(&mut world.app, &path);
    assert_eq!(failure.is_some(), is_refused, "{doc:?}: {failure:?}");
}

#[test]
fn a_document_nothing_is_wrong_with_takes_edits_and_its_save() {
    for doc in WITH_FILE {
        assert_row(&mut World::new(), doc, false, None);
    }
}

/// A lease holds the edits only. The save is never asked of it.
#[test]
fn a_lease_alone_refuses_the_edits_and_not_the_save() {
    for doc in WITH_FILE {
        let mut world = World::new();
        let path = world.path(doc);
        let (host, book) = holder_host();
        world.app.install_extensions(host);
        hold(&book, &path);

        assert_eq!(listed(&mut world, &path)["read_only"], false, "{doc:?}");
        assert_eq!(holders(&mut world, doc)["editable"], false, "{doc:?}");
        assert_eq!(cause_of(&mut world, doc), None, "{doc:?}");
        let edit = world.app.refuse_if_leased(&path, EditKind::Edit);
        assert!(edit.is_some(), "{doc:?}: the edit");
        assert_save(&mut world, doc, false);
    }
}

#[test]
fn a_newer_project_takes_edits_and_its_save_is_refused() {
    let mut world = World::new();
    make_read_only(&mut world);
    assert_row(&mut world, Doc::Project, false, Some("newer_format"));
}

#[test]
fn a_document_that_refuses_edits_and_its_save_says_both() {
    for (doc, cause) in [
        (Doc::Sheet, "newer_format"),
        (Doc::Board, "newer_format"),
        (Doc::Diagram, "newer_format"),
        (Doc::Symbol, "repaired"),
    ] {
        let mut world = World::new();
        make_read_only(&mut world);
        assert_row(&mut world, doc, true, Some(cause));
    }
}

/// The lease is told in `holders` and the save in `save_refused`: the reason
/// holds nothing an extension said.
#[test]
fn a_lease_does_not_change_why_a_save_is_refused() {
    let mut world = World::new();
    make_read_only(&mut world);
    let (host, book) = holder_host();
    world.app.install_extensions(host);
    hold(&book, &world.path(Doc::Project));
    let held = holders(&mut world, Doc::Project);
    assert_eq!(held["editable"], false, "{held}");
    assert_eq!(held["holders"][0]["kind"], "lease", "{held}");
    let said = &held["save_refused"];
    assert_eq!(said["cause"], "newer_format", "{held}");
    let reason = said["reason"].as_str().expect("a reason");
    assert!(!reason.contains(HELD_REASON), "{reason}");
}

/// These two sheets refuse edits, and their save writes back what was read.
/// The answer says what the save does.
#[test]
fn a_device_sheet_and_one_without_its_bodies_refuse_edits_and_take_a_save() {
    let mut device = SchematicSheet::default();
    device.unknown.library_device = Some("Parts".into());
    let (text, _) = waiting_sheet();
    for sheet in [device, read_sheet(&text)] {
        let mut world = World::new();
        let path = world.path(Doc::Sheet);
        let engine = signex_engine::Engine::new(sheet).unwrap();
        world.app.document_state.insert_engine(path, engine);
        assert_row(&mut world, Doc::Sheet, true, None);
    }
}

/// The part of the sheet, the name of the project file that holds its body
/// and the body itself all come back from the file the save wrote. The paper
/// held is not the paper of the file, so the save has something to write.
#[test]
fn a_plain_save_of_a_sheet_without_its_bodies_loses_nothing() {
    let (text, table) = waiting_sheet();
    let mut before = read_sheet(&text);
    assert_eq!(before.symbols.len(), 1);
    assert_ne!(before.paper_size, "A3");
    before.paper_size = "A3".into();
    let mut world = World::new();
    let path = world.path(Doc::Sheet);
    std::fs::write(&path, &text).expect("the sheet file");
    let mut engine = signex_engine::Engine::new(before.clone()).unwrap();
    engine.set_path(Some(path.clone()));
    let docs = &mut world.app.document_state;
    docs.insert_engine(path.clone(), engine);
    docs.mark_document_dirty(&path);
    crate::test_adapter::saves_to_disk(&mut world.app);

    let task = world.app.begin_document_path_save(&path);
    settle_task(&mut world.app, task.expect("the save starts"));

    let docs = &world.app.document_state;
    assert!(!docs.is_document_dirty(&path), "the save landed");
    let mut after = read_sheet(&std::fs::read_to_string(&path).expect("the file"));
    assert_eq!(after.paper_size, "A3", "the save wrote the held sheet");
    assert_eq!(after.symbols, before.symbols);
    assert_eq!(after.unknown.body_table, before.unknown.body_table);
    assert!(table.hydrate(&mut after), "the project gives the body");
    assert_eq!(after.lib_symbols.len(), 1);
}

fn read_sheet(text: &str) -> SchematicSheet {
    let sheet = SnxSchematic::parse(text).expect("parses").sheet;
    assert!(sheet.unknown.bodies_pending, "the file names its body only");
    sheet
}

/// The file of a sheet with one part whose body is in its project, and the
/// project's table that holds it.
fn waiting_sheet() -> (String, ProjectLibSymbols) {
    let mut sheet = SchematicSheet {
        uuid: uuid::Uuid::from_u128(0x51),
        paper_size: "A4".into(),
        ..Default::default()
    };
    let body = serde_json::json!({ "id": "L:A", "pin_name_offset": 0.5 });
    let body = serde_json::from_value(body).expect("a library symbol");
    let body_ref = sheet.embed_body(body).expect("the first body");
    sheet.symbols.push(signex_types::schematic::Symbol {
        uuid: uuid::Uuid::from_u128(0xA1),
        lib_id: "L:A".into(),
        body_ref,
        reference: "U1".into(),
        ..Default::default()
    });
    let mut table = ProjectLibSymbols::default();
    let hoisted = table.hoist_sheets([("a.snxsch", &sheet)]);
    hoisted.expect("one body");
    let storage = BodyStorage::Project {
        table: &table,
        project_file: "p.snxprj",
    };
    let text = SnxSchematic::new(sheet).write_string_as(storage);
    (text.expect("encodes"), table)
}

#[test]
fn a_newer_board_with_no_tab_still_says_its_save_is_refused() {
    let mut world = World::new();
    make_read_only(&mut world);
    park_board(&mut world);
    let cause = cause_of(&mut world, Doc::Board);
    assert_eq!(cause.as_deref(), Some("newer_format"));
    assert_save(&mut world, Doc::Board, true);
}

/// A project that kept its content when a branch switch rewrote its file.
#[test]
fn a_project_behind_its_file_says_its_save_is_refused() {
    let mut world = World::new();
    let docs = &mut world.app.document_state;
    docs.projects_behind_disk.insert(docs.projects[0].id);
    let cause = cause_of(&mut world, Doc::Project);
    assert_eq!(cause.as_deref(), Some("stale_content"));
    assert_save(&mut world, Doc::Project, true);
}

/// A board that could not be read again after a History restore: its tab
/// stays, and the project still names its file.
#[test]
fn a_board_that_was_not_read_again_says_its_save_is_refused() {
    let mut world = World::new();
    let path = world.path(Doc::Board);
    let docs = &mut world.app.document_state;
    docs.projects[0].data.pcb_file = Some("b.snxpcb".into());
    docs.boards.remove(&path).expect("the board is held");
    let cause = cause_of(&mut world, Doc::Board);
    assert_eq!(cause.as_deref(), Some("stale_content"));
    assert_save(&mut world, Doc::Board, true);
}

/// The library file of a local library made around the symbol and footprint.
fn library_on_disk(world: &World) -> PathBuf {
    mount_local_library(&mut LibraryState::default(), world.dir.path(), LIBRARY)
}

#[test]
fn a_symbol_or_footprint_of_a_read_only_library_takes_edits_and_no_save() {
    for doc in [Doc::Symbol, Doc::Footprint] {
        let mut world = World::new();
        let file = library_on_disk(&world);
        let library = &mut world.app.library;
        library.open_library_read_only(file).expect("mounted");
        let said = &holders(&mut world, doc)["save_refused"]["reason"];
        let reason = said.as_str().expect("a reason");
        assert!(reason.contains("nothing is saved into it"), "{reason}");
        assert_row(&mut world, doc, false, Some("library_read_only"));
    }
}

#[test]
fn a_symbol_or_footprint_of_a_server_library_takes_edits_and_no_save() {
    for doc in [Doc::Symbol, Doc::Footprint] {
        let mut world = World::new();
        let dir = world.dir.path().to_path_buf();
        mount_server_library(&mut world.app.library, &dir, LIBRARY);
        assert_row(&mut world, doc, false, Some("library_on_server"));
    }
}

/// Its symbols are the files in its `symbols` folder.
#[test]
fn a_symbol_of_a_library_without_its_history_names_that_cause() {
    let mut world = World::new();
    let file = library_on_disk(&world);
    let library = &mut world.app.library;
    let mounted = library.open_library_read_only(file.clone());
    mounted.expect("mounted");
    library.history_missing.insert(file.clone());

    let held_at = world.path(Doc::Symbol);
    let path = file.with_file_name("symbols").join("s.snxsym");
    let editors = &mut world.app.document_state.symbol_editors;
    let editor = editors.remove(&held_at).expect("the symbol is held");
    editors.insert(path.clone(), editor);

    let said = listed(&mut world, &path)["save_refused"].clone();
    assert_eq!(said["cause"], "library_history_missing", "{said}");
    crate::test_adapter::saves_to_disk(&mut world.app);
    let failure = save_all_failure(&mut world.app, &path);
    let failure = failure.expect("the save is refused");
    assert!(failure.contains("Git history is missing"), "{failure}");
}

/// The rules of a library's own files: a sheet beside them is saved.
#[test]
fn a_sheet_in_the_folder_of_a_read_only_library_is_not_called_refused() {
    let mut world = World::new();
    let dir = world.dir.path().to_path_buf();
    let around = dir.parent().expect("a parent folder");
    let name = dir.file_name().expect("a name").to_string_lossy();
    let file = mount_local_library(&mut LibraryState::default(), around, &name);
    let library = &mut world.app.library;
    library.open_library_read_only(file).expect("mounted");
    assert_eq!(cause_of(&mut world, Doc::Sheet), None);
    assert_save(&mut world, Doc::Sheet, false);
}

/// An answer the way a client from before the field reads it: the keys it
/// knows, each with the type it had.
#[test]
fn a_client_that_does_not_know_the_field_reads_the_answers_as_before() {
    #[derive(serde::Deserialize)]
    struct List {
        count: usize,
        documents: Vec<Row>,
    }
    #[derive(serde::Deserialize)]
    #[expect(dead_code, reason = "only their types are checked")]
    struct Row {
        id: Option<String>,
        kind: String,
        path: Option<String>,
        name: String,
        project: Option<Value>,
        loaded: bool,
        dirty: bool,
        read_only: bool,
        saving: bool,
        open_in_window: bool,
    }
    #[derive(serde::Deserialize)]
    struct Holders {
        loaded: bool,
        editable: bool,
        holders: Vec<Value>,
    }
    let mut world = World::new();
    make_read_only(&mut world);
    let list = answer(&mut world.app, "list_documents", &[]);
    let refused = list["documents"].as_array().expect("documents").iter();
    let refused = refused.filter(|row| row["save_refused"].is_object());
    assert_eq!(refused.count(), 5, "{list}");
    let list: List = serde_json::from_value(list).expect("the list parses");
    assert_eq!(list.count, list.documents.len());

    let held = holders(&mut world, Doc::Project);
    assert!(held["save_refused"].is_object(), "{held}");
    let held: Holders = serde_json::from_value(held).expect("the holders parse");
    assert!(held.loaded && held.editable && held.holders.is_empty());
}
