//! #3740: the Parameter Manager derives its listing (part count, columns,
//! filtered rows) once per key, however many times a view pass reads it,
//! and the listing is the one the pure table derivation gives.

use std::path::{Path, PathBuf};

use signex_types::schematic::{SchematicSheet, Symbol};
use uuid::Uuid;

use super::derive_listing;
use crate::app::state::document_memos::PARAMETER_LISTINGS;
use crate::app::view::parameter_manager::{TableBody, parameter_keys, table_body};
use crate::app::{Message, ParameterManagerMsg as Pm, Signex, TabInfo, TabKind};

const SHEET: &str = "/w/listing.snxsch";

/// How many listings this thread derived.
fn listings() -> usize {
    PARAMETER_LISTINGS.with(std::cell::Cell::get)
}

fn part(n: u128, reference: &str, footprint: &str) -> Symbol {
    let mut sym = Symbol {
        uuid: Uuid::from_u128(n),
        lib_id: "Device:R".to_string(),
        reference: reference.to_string(),
        value: "10k".to_string(),
        footprint: footprint.to_string(),
        ..Default::default()
    };
    sym.fields.insert("Tolerance".to_string(), "1%".to_string());
    sym
}

fn power(n: u128) -> Symbol {
    Symbol {
        uuid: Uuid::from_u128(n),
        reference: "#PWR1".to_string(),
        is_power: true,
        ..Default::default()
    }
}

/// An app with the Parameter Manager open on one sheet: a power port
/// between R1 and R2, then U1.
fn app() -> Signex {
    let (mut app, _task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let sheet = SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".to_string(),
        symbols: vec![
            part(1, "R1", "R_0603"),
            power(9),
            part(2, "R2", "R_0805"),
            part(3, "U1", "QFN-32"),
        ],
        ..Default::default()
    };
    let path = PathBuf::from(SHEET);
    app.document_state.engines.insert(
        path.clone(),
        signex_engine::Engine::new(sheet).expect("engine"),
    );
    app.document_state.tabs.push(TabInfo {
        title: "listing".to_string(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(path);
    let _ = app.update(Message::ParameterManager(Pm::Open));
    app
}

/// One view pass: the title bar's subtitle and the table laid out at two
/// widths, as `responsive` lays it out per size, on the closed pages the
/// view build took once (#3736).
fn view_pass(app: &Signex) {
    let _ = app.parameter_manager_subtitle();
    let pages = app.shown_closed_pages();
    let _ = app.view_parameter_table_area(&pages, 800.0);
    let _ = app.view_parameter_table_area(&pages, 1200.0);
}

#[test]
fn a_view_pass_derives_the_listing_once_per_key() {
    let mut app = app();
    let before = listings();
    view_pass(&app);
    assert_eq!(listings() - before, 1, "one derivation for the whole pass");
    view_pass(&app);
    assert_eq!(listings() - before, 1, "an unchanged key is shared");

    // An edit moves the sheet's revision: derived afresh, then shared.
    let _ = app.update(Message::ParameterManager(Pm::Edit {
        sheet: PathBuf::from(SHEET),
        symbol_uuid: Uuid::from_u128(2),
        key: "MPN".to_string(),
        value: "RC0805".to_string(),
    }));
    let edited = listings();
    view_pass(&app);
    view_pass(&app);
    assert_eq!(listings() - edited, 1);
    let sheets = app.parameter_documents();
    assert_eq!(app.parameter_listing(&sheets).keys, ["MPN", "Tolerance"]);

    // A new filter is a new key.
    let _ = app.update(Message::ParameterManager(Pm::FilterChanged(
        "0805".to_string(),
    )));
    let filtered = listings();
    view_pass(&app);
    assert_eq!(listings() - filtered, 1);
    let sheets = app.parameter_documents();
    let listing = app.parameter_listing(&sheets);
    assert_eq!(listing.part_count, 3, "the count ignores the filter");
    let shown: Vec<&str> = (listing.rows.iter())
        .map(|row| row.reference.as_str())
        .collect();
    assert_eq!(shown, ["R2"]);

    // A new read of the closed sheets is new content, even at one length.
    app.ui_state.parameter_table.closed.sheets = std::sync::Arc::default();
    let reread = listings();
    view_pass(&app);
    view_pass(&app);
    assert_eq!(listings() - reread, 1);
}

/// The listing lists what the pure table derivation lists, under any
/// filter, and points each row at its own part.
#[test]
fn the_listing_is_the_table_body() {
    let app = app();
    let en = signex_i18n::I18n::en_us();
    let sheets = app.parameter_documents();
    for filter in ["", "r", "QFN", "0805", "C99"] {
        let listing = derive_listing(&en, filter, &sheets);
        assert_eq!(listing.keys, parameter_keys(&sheets), "{filter:?}");
        assert_eq!(listing.sheet_paths.len(), sheets.len());
        assert_eq!(&*listing.sheet_paths[0], Path::new(SHEET));
        match table_body(&en, filter, &sheets) {
            TableBody::NoMatch => assert!(listing.is_no_match, "{filter:?}"),
            TableBody::Rows(rows) => {
                assert!(!listing.is_no_match, "{filter:?}");
                let expected: Vec<(String, Uuid)> = (rows.iter())
                    .map(|row| (row.reference.to_string(), row.symbol.uuid))
                    .collect();
                let got: Vec<(String, Uuid)> = (listing.rows.iter())
                    .map(|row| {
                        let symbol = listing.symbol_of(&sheets, row).expect("a listed part");
                        (row.reference.clone(), symbol.uuid)
                    })
                    .collect();
                assert_eq!(got, expected, "{filter:?}");
            }
        }
    }
    let all = derive_listing(&en, "", &sheets);
    assert_eq!(all.part_count, 3, "the power port is not a part");
    assert_eq!(
        (all.rows.iter()).map(|row| row.symbol).collect::<Vec<_>>(),
        [0, 2, 3],
        "indices step over the power port"
    );
}
