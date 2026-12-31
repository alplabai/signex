//! The library columns over the `bom_lib` fixture project (see
//! `tests/fixtures/README.md`) and a library answered from memory.

use std::path::Path;

use chrono::Duration;
use serde_json::Value;
use signex_library::age_label;
use signex_output::bom::library_row_key;
use signex_output::{BomColumn, BomExporter, BomOptions, Exporter};
use uuid::Uuid;

use super::fixture::{
    LIBRARY, LIBRARY_FILE, NAND, RESISTOR, ROW_1K, ROW_10K, ROW_NAND, THREE_DAYS_AFTER_FETCH,
    bom_lib_files, conformance, lib_id,
};
use super::{LibraryColumns, library_columns, read_library_columns};
use crate::clock::document_facts;
use crate::files::FileError;
use crate::scope::build_scope;
use crate::testing::{MemoryFiles, flat_fixture};

fn columns_of(files: &MemoryFiles) -> LibraryColumns {
    library_columns(Path::new("p/bom_lib.snxprj"), files).expect("the project reads")
}

/// The fixture project with its `libraries` list changed by `edit`.
fn with_libraries(edit: impl FnOnce(&mut Vec<Value>)) -> MemoryFiles {
    let mut project: Value = serde_json::from_slice(include_bytes!(
        "../../tests/fixtures/bom_lib/bom_lib.snxprj"
    ))
    .expect("the fixture project is JSON");
    edit(
        project["libraries"]
            .as_array_mut()
            .expect("a list of libraries"),
    );
    bom_lib_files().with(
        "/work/p/bom_lib.snxprj",
        serde_json::to_vec(&project).expect("encodes"),
    )
}

#[test]
fn the_declared_librarys_cached_prices_fill_the_price_book() {
    let files = bom_lib_files().with_library(LIBRARY_FILE, conformance());

    let columns = columns_of(&files);

    let key = library_row_key(&LIBRARY.to_string(), &ROW_10K.to_string());
    let quote = &columns.price_book.by_row[&key][0];
    assert_eq!(quote.distributor, "ExampleDistributor");
    assert_eq!(quote.currency, "EUR");
    assert_eq!(quote.stock, Some(5000));
    assert_eq!(quote.breaks, vec![(1, 0.1), (100, 0.02)]);
    assert_eq!(quote.age, age_label(Duration::days(3)));
    assert!(columns.price_book.by_mpn.contains_key("EX-R0603-10K"));
    assert_eq!(columns.price_book.by_row.len(), 1, "only one row is priced");
    assert!(columns.notes.is_empty(), "{:?}", columns.notes);
}

#[test]
fn every_row_of_the_library_has_its_lifecycle_word() {
    let files = bom_lib_files().with_library(LIBRARY_FILE, conformance());

    let book = columns_of(&files).lifecycle_book;

    let word =
        |row: Uuid| book.by_row[&library_row_key(&LIBRARY.to_string(), &row.to_string())].clone();
    assert_eq!(word(ROW_10K), "Active");
    assert_eq!(word(ROW_1K), "Draft");
    assert_eq!(word(ROW_NAND), "In review");
    assert_eq!(book.by_mpn["EX-R0603-10K"], "Active");
}

#[test]
fn a_placed_symbol_is_named_by_its_library_and_symbol() {
    let files = bom_lib_files().with_library(LIBRARY_FILE, conformance());

    let names = columns_of(&files).names;

    assert_eq!(names[&lib_id(RESISTOR)], "Conformance/Resistor");
    assert_eq!(names[&lib_id(NAND)], "Conformance/Dual NAND");
    assert!(
        !names.contains_key("Device:R"),
        "a loose symbol has no library to name it"
    );
}

/// The BOM cells with the library columns shown: the project's R3 is placed
/// without a link and carries the MPN of the priced row.
#[test]
fn the_library_columns_reach_the_bom_cells_by_row_and_by_mpn() {
    let files = bom_lib_files().with_library(LIBRARY_FILE, conformance());
    let scope = build_scope(
        &files,
        Path::new("p/bom_lib.snxprj"),
        "BOM",
        false,
        document_facts(THREE_DAYS_AFTER_FETCH),
    )
    .unwrap_or_else(|_| panic!("the project reads"));
    let columns = read_library_columns(&files, &scope.project, &scope.ctx);
    let ctx = scope.ctx;
    let options = BomOptions {
        library_names: columns.names,
        columns: vec![
            BomColumn::Designator,
            BomColumn::LibRef,
            BomColumn::UnitPrice,
            BomColumn::Currency,
            BomColumn::Lifecycle,
        ],
        price_book: columns.price_book,
        lifecycle_book: columns.lifecycle_book,
        ..BomOptions::default()
    };

    let output = BomExporter.export(&ctx, &options).expect("the BOM exports");

    let csv = String::from_utf8(output.bytes).expect("a CSV is UTF-8");
    let line = |designator: &str| {
        csv.lines()
            .find(|line| line.starts_with(designator))
            .unwrap_or_else(|| panic!("no line for {designator} in:\n{csv}"))
            .to_string()
    };
    let r1 = line("R1");
    assert!(r1.contains("Conformance/Resistor"), "{r1}");
    assert!(r1.contains("0.1"), "{r1}");
    assert!(r1.contains("EUR"), "{r1}");
    assert!(r1.contains("Active"), "{r1}");
    let r2 = line("R2");
    assert!(r2.contains("Draft"), "{r2}");
    assert!(!r2.contains("EUR"), "an unpriced row has no currency: {r2}");
    let u1 = line("U1");
    assert!(u1.contains("Conformance/Dual NAND"), "{u1}");
    assert!(u1.contains("In review"), "{u1}");
    let r3 = line("R3");
    assert!(r3.contains("EUR"), "matched by its MPN: {r3}");
    assert!(r3.contains("Active"), "matched by its MPN: {r3}");
    assert!(r3.contains("Device:R"), "no library, no name: {r3}");
}

#[test]
fn a_library_server_library_is_skipped_with_a_note_and_its_parts_stay_blank() {
    let files = bom_lib_files().with_unreadable_library(
        LIBRARY_FILE,
        FileError::Other("belongs to a library server (mode = database)".into()),
    );

    let columns = columns_of(&files);

    assert!(columns.price_book.is_empty());
    assert!(columns.lifecycle_book.by_row.is_empty());
    assert!(columns.names.is_empty());
    assert_eq!(columns.notes.len(), 1, "{:?}", columns.notes);
    let note = &columns.notes[0];
    assert!(note.starts_with("BOM: library "), "{note}");
    assert!(note.contains("skipped"), "{note}");
    assert!(note.contains("belongs to a library server"), "{note}");
}

#[test]
fn a_missing_library_file_is_skipped_with_a_note() {
    let files = bom_lib_files();

    let columns = columns_of(&files);

    assert!(columns.price_book.is_empty());
    assert_eq!(columns.notes.len(), 1, "{:?}", columns.notes);
    assert!(
        columns.notes[0].contains("not found"),
        "{:?}",
        columns.notes
    );
}

#[test]
fn what_a_library_could_not_read_is_said_and_the_rest_is_used() {
    let mut rows = conformance();
    rows.problems
        .push("table logic: rows not read: unreadable".into());
    let files = bom_lib_files().with_library(LIBRARY_FILE, rows);

    let columns = columns_of(&files);

    assert_eq!(
        columns.notes,
        ["BOM: Conformance: table logic: rows not read: unreadable"]
    );
    assert!(!columns.price_book.is_empty());
}

#[test]
fn a_library_listed_twice_is_used_once() {
    let copy = "/work/p/libs/Copy/Conformance.snxlib";
    let files = with_libraries(|libraries| {
        let mut again = libraries[0].clone();
        again["path"] = Value::from("libs/Copy/Conformance.snxlib");
        libraries.push(again);
    })
    .with_library(LIBRARY_FILE, conformance())
    .with_library(copy, conformance());

    let columns = columns_of(&files);

    assert_eq!(files.asked_libraries().len(), 2);
    assert!(columns.notes.is_empty(), "{:?}", columns.notes);
    assert_eq!(columns.price_book.by_row.len(), 1);
}

#[test]
fn a_project_local_library_outside_the_project_folder_is_not_read() {
    let files = with_libraries(|libraries| {
        libraries[0]["path"] = Value::from("../elsewhere/Conformance.snxlib");
    })
    .with_library("/work/elsewhere/Conformance.snxlib", conformance());

    let columns = columns_of(&files);

    assert!(files.asked_libraries().is_empty());
    assert!(columns.price_book.is_empty());
    assert_eq!(columns.notes.len(), 1, "{:?}", columns.notes);
    assert!(
        columns.notes[0].contains("project folder"),
        "{:?}",
        columns.notes
    );
}

/// #4217: a relative shared library is read from the project's folder, as
/// the app mounts it, not from the run's working folder (`/work`), and its
/// `..` is no refusal: only a project-local library must stay inside.
#[test]
fn a_relative_shared_library_is_read_from_the_project_folder() {
    let files = with_libraries(|libraries| {
        libraries[0]["path"] = Value::from("../shared/Conformance.snxlib");
        libraries[0]["kind"] = Value::from("shared");
    })
    .with_library("/work/shared/Conformance.snxlib", conformance());

    let columns = columns_of(&files);

    assert_eq!(
        files.asked_libraries(),
        vec![Path::new("/work/shared/Conformance.snxlib").to_path_buf()]
    );
    assert!(columns.notes.is_empty(), "{:?}", columns.notes);
    assert_eq!(columns.price_book.by_row.len(), 1);
}

#[test]
fn a_project_local_library_behind_a_link_out_of_the_project_is_not_read() {
    let files = bom_lib_files()
        .escaping("/work/p/libs")
        .with_library(LIBRARY_FILE, conformance());

    let columns = columns_of(&files);

    assert!(files.asked_libraries().is_empty());
    assert_eq!(columns.notes.len(), 1, "{:?}", columns.notes);
}

#[test]
fn a_project_that_declares_no_library_reads_none_and_leaves_the_columns_blank() {
    let files = flat_fixture();

    let columns = library_columns(Path::new("p/flat.snxprj"), &files).expect("the project reads");

    assert!(files.asked_libraries().is_empty());
    assert!(columns.price_book.is_empty());
    assert!(columns.lifecycle_book.by_row.is_empty());
    assert!(columns.names.is_empty());
    assert!(columns.notes.is_empty());
}
