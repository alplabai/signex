//! Approved MPNs in the export: a line's preferred MPN, then the project's
//! alternates looked up in the open libraries, in a CSV, an XLSX and a
//! snapshot. A row whose library is not open keeps its key.

use std::collections::HashMap;
use std::path::PathBuf;

use signex_library::ManufacturerPart;
use signex_types::bom_snapshot::{self, SnapshotProject};
use signex_types::project::BomLineAlternates;
use uuid::Uuid;

use super::approved::Resolved;
use super::msg::ExportKind;
use super::rows::sheet_of;
use super::snapshot::{snapshot_of, tab_of};
use super::state::Alternates;
use crate::app::Signex;
use crate::app::bom_tab::tests_data::{shown, tab};
use crate::app::state::ProjectId;
use crate::library::state::{LibraryDisplaySettings, OpenLibrary};

const PREFERRED: &str = "GRM21BR71E106KA73L";

fn library_id() -> Uuid {
    Uuid::from_u128(77)
}

fn key(row: u128) -> String {
    format!("{}/{}", library_id(), Uuid::from_u128(row))
}

/// The key of a row of a library that is not open.
fn lost_key() -> String {
    format!("{}/{}", Uuid::from_u128(9_999), Uuid::from_u128(1))
}

fn part_row(row: u128, maker: &str, mpn: &str) -> signex_library::ComponentRow {
    let mut part = crate::library::component_preview::test_row();
    part.row_id = Uuid::from_u128(row);
    part.primary_mpn = ManufacturerPart::draft(maker, mpn);
    part
}

/// The fixture app with the 10uF line listing three alternates: two in an
/// open library and one in a library that is not open.
fn app_with_alternates() -> (Signex, ProjectId, String) {
    let (mut app, id) = shown();
    let line = tab(&app, id).model().expect("lines").lines[0].id.clone();
    app.document_state.projects[0].data.bom_alternates = vec![BomLineAlternates {
        line: line.clone(),
        rows: vec![key(1001), key(1002), lost_key()],
        unknown: Default::default(),
    }];
    app.library.open_libraries.push(OpenLibrary {
        root: PathBuf::from("/tmp/approved/P.snxlib"),
        display_name: "P".into(),
        library_id: library_id(),
        tables: HashMap::from([(
            "Parts".to_string(),
            vec![
                part_row(1001, "Yageo", "ALT-A"),
                part_row(1002, "", "ALT-B"),
            ],
        )]),
        cached_components: Vec::new(),
        cached_symbols: Vec::new(),
        cached_footprints: Vec::new(),
        cached_sims: Vec::new(),
        cached_classes: Vec::new(),
        observed_stamp: None,
        dangling: Default::default(),
        pricing: Default::default(),
        alternate_supply: Default::default(),
        own_edit_stamp: None,
        display: LibraryDisplaySettings::default(),
        provenance: Default::default(),
    });
    (app, id, line)
}

fn resolved(app: &Signex, id: ProjectId) -> Resolved {
    app.approved_book(id, tab(app, id))
}

fn csv(app: &Signex, id: ProjectId, way: Alternates) -> Vec<String> {
    let book = resolved(app, id).book;
    let sheet = sheet_of(&app.ui_state.i18n, tab(app, id), way, &book).expect("a model");
    let text = String::from_utf8(sheet.csv().expect("a CSV")).expect("UTF-8");
    text.trim_start_matches('\u{feff}')
        .split("\r\n")
        .filter(|row| !row.is_empty())
        .map(str::to_string)
        .collect()
}

#[test]
fn the_alternates_are_named_by_their_library_rows_preferred_first() {
    let (app, id, line) = app_with_alternates();
    let resolved = resolved(&app, id);
    let listed: Vec<(&str, Option<&str>)> = resolved.book[&line]
        .iter()
        .map(|part| (part.mpn.as_str(), part.manufacturer.as_deref()))
        .collect();
    let lost = lost_key();
    assert_eq!(
        listed,
        [
            (PREFERRED, Some("Murata")),
            ("ALT-A", Some("Yageo")),
            ("ALT-B", None),
            (lost.as_str(), None),
        ]
    );
    // The one row of a closed library is the one that is counted.
    assert_eq!(resolved.unresolved, 1);
    // A line with no alternate lists its preferred MPN alone.
    let ten_k = &tab(&app, id).model().expect("lines").lines[1];
    assert_eq!(resolved.book[&ten_k.id].len(), 1);
}

#[test]
fn preferred_only_writes_the_preferred_mpn_alone() {
    let (app, id, _) = app_with_alternates();
    let rows = csv(&app, id, Alternates::PreferredOnly);
    assert_eq!(rows.len(), 1 + 6);
    assert_eq!(rows[0].split(',').count(), 13);
    assert!(rows.iter().all(|row| !row.contains("ALT-")), "{rows:#?}");
}

#[test]
fn extra_columns_hold_each_alternate_and_the_key_of_a_lost_one() {
    let (app, id, _) = app_with_alternates();
    let rows = csv(&app, id, Alternates::ExtraColumns);
    assert_eq!(rows.len(), 1 + 6);
    assert!(
        rows[0].ends_with(",Status,MPN 2,Manufacturer 2,MPN 3,Manufacturer 3,MPN 4,Manufacturer 4"),
        "{}",
        rows[0]
    );
    let ten = rows
        .iter()
        .find(|row| row.contains(PREFERRED))
        .expect("the 10uF line");
    assert!(
        ten.ends_with(&format!(",OK,ALT-A,Yageo,ALT-B,,{},", lost_key())),
        "{ten}"
    );
}

#[test]
fn extra_rows_put_each_alternate_under_its_line() {
    let (app, id, _) = app_with_alternates();
    let rows = csv(&app, id, Alternates::ExtraRows);
    assert_eq!(rows.len(), 1 + 6 + 3, "{rows:#?}");
    let at = rows
        .iter()
        .position(|row| row.contains(PREFERRED))
        .expect("the 10uF line");
    assert_eq!(rows[at + 1], "1,10uF,,,,ALT-A,Yageo,,,,,,");
    assert_eq!(rows[at + 2], "1,10uF,,,,ALT-B,,,,,,,");
    assert_eq!(rows[at + 3], format!("1,10uF,,,,{},,,,,,,", lost_key()));
}

#[test]
fn the_xlsx_has_the_alternates_too() {
    let (app, id, _) = app_with_alternates();
    let book = resolved(&app, id).book;
    let sheet = sheet_of(
        &app.ui_state.i18n,
        tab(&app, id),
        Alternates::ExtraColumns,
        &book,
    )
    .expect("a model");
    assert_eq!(sheet.columns.len(), 13 + 6);
    assert_eq!(&sheet.xlsx().expect("an XLSX")[..2], b"PK");
}

#[test]
fn the_snapshot_lists_the_approved_mpns_with_one_preferred() {
    let (app, id, line) = app_with_alternates();
    let book = resolved(&app, id).book;
    let project = SnapshotProject {
        name: "ProjectA".into(),
        path: "ProjectA.snxprj".into(),
    };
    let snapshot =
        snapshot_of(tab(&app, id), project, "2026-12-06T09:30:00Z".into(), &book).expect("a model");
    let ten_uf = snapshot.lines.iter().find(|l| l.id == line).expect("line");
    let listed: Vec<(&str, bool)> = ten_uf
        .approved
        .iter()
        .map(|part| (part.mpn.as_str(), part.preferred))
        .collect();
    let lost = lost_key();
    assert_eq!(
        listed,
        [
            (PREFERRED, true),
            ("ALT-A", false),
            ("ALT-B", false),
            (lost.as_str(), false),
        ]
    );
    // It is a snapshot the codec accepts.
    let text = bom_snapshot::encode(&snapshot);
    assert_eq!(bom_snapshot::decode(&text), Ok(snapshot.clone()));

    // Opened again, the tab keeps the list for its own export.
    let opened = tab_of(&snapshot, PathBuf::from("/x/a.snxbom"));
    let again = app.approved_book(id, &opened);
    let mpns: Vec<&str> = again.book[&line]
        .iter()
        .map(|part| part.mpn.as_str())
        .collect();
    assert_eq!(mpns, [PREFERRED, "ALT-A", "ALT-B", lost.as_str()]);
    assert_eq!(again.unresolved, 0);
}

#[test]
fn a_row_that_cannot_be_named_is_counted_in_messages_once_per_export() {
    let (app, id, _) = app_with_alternates();
    let said = crate::diagnostics::said_on_this_thread;
    let before = said();
    assert!(app.prepare_export(id, ExportKind::Csv).is_some());
    assert_eq!(said(), before + 1);
    assert!(app.prepare_export(id, ExportKind::Snapshot).is_some());
    assert_eq!(said(), before + 2);
    assert!(
        crate::diagnostics::recent_entries()
            .iter()
            .any(|entry| entry.message.contains(
                "One approved MPN is in no open library, so its row key stands in its place."
            )),
        "{:#?}",
        crate::diagnostics::recent_entries()
    );
}

#[test]
fn nothing_is_said_when_every_alternate_is_named_or_not_written() {
    let (mut app, id, line) = app_with_alternates();
    let said = crate::diagnostics::said_on_this_thread;
    // Preferred only: the alternates are not in the file, so no line.
    let before = said();
    app.document_view
        .bom_studio_tabs
        .get_mut(&id)
        .expect("the tab")
        .export
        .alternates = Alternates::PreferredOnly;
    assert!(app.prepare_export(id, ExportKind::Csv).is_some());
    assert_eq!(said(), before);
    // Every row found: no line either.
    app.document_state.projects[0].data.bom_alternates = vec![BomLineAlternates {
        line,
        rows: vec![key(1001)],
        unknown: Default::default(),
    }];
    app.document_view
        .bom_studio_tabs
        .get_mut(&id)
        .expect("the tab")
        .export
        .alternates = Alternates::ExtraColumns;
    assert!(app.prepare_export(id, ExportKind::Csv).is_some());
    assert_eq!(said(), before);
}
