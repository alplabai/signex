//! #3131 — a part placed from a row takes the row's Value parameter, else its
//! MPN, else the symbol's comment. Two rows sharing one symbol each place
//! with their own value from the picker, the Components panel and a board.

use std::path::{Path, PathBuf};

use signex_app::app::Message;
use signex_app::library::LibraryMessage;
use signex_app::library::place::resolve_board_part;
use signex_library::adapter::LibraryAdapter;
use signex_library::adapters::local_git::LocalGitAdapter;
use signex_library::identity::InternalPn;
use signex_library::param::{ParamMap, ParamValue};
use signex_library::{RowId, VALUE_PARAM};
use uuid::Uuid;

use crate::library_place_symbol::{
    Fixture, PLACE_AT, app_with_library, click, doc, fixture_with_parameters,
};
use crate::settle_support::settle;

fn value_param(value: &str) -> ParamMap {
    let mut parameters = ParamMap::new();
    parameters.insert(VALUE_PARAM.into(), ParamValue::Text(value.into()));
    parameters
}

/// A library whose row `f.row_id` has Value 10k, plus a second row on the
/// same symbol with Value 4k7. Returns the second row's id.
fn two_rows_on_one_symbol() -> (Fixture, Uuid) {
    let f = fixture_with_parameters("IC", value_param("10k"));
    let adapter = LocalGitAdapter::open(&f.snxlib).expect("open");
    let mut second = adapter.read_row("ICs", RowId(f.row_id)).expect("row");
    second.row_id = Uuid::now_v7();
    second.internal_pn = InternalPn::new("SNX-TWO-4K7");
    second.parameters = value_param("4k7");
    second.server_revision = None;
    let id = second.row_id;
    adapter.insert_row("ICs", second, "seed").expect("insert");
    (f, id)
}

/// The value the part placed by `message` takes, in a fresh app.
fn placed_value(f: &Fixture, message: Message) -> String {
    let mut app = app_with_library(f);
    settle(&mut app, message);
    click(&mut app, PLACE_AT);
    let symbols = &doc(&app).symbols;
    assert_eq!(symbols.len(), 1, "one part placed");
    symbols[0].value.clone()
}

#[test]
fn the_picker_and_the_components_panel_place_each_row_with_its_value() {
    let (f, second) = two_rows_on_one_symbol();
    for (row, want) in [(f.row_id, "10k"), (second, "4k7")] {
        let picked = Message::Library(LibraryMessage::PlaceLibraryComponent {
            library_path: f.snxlib.clone(),
            table: "ICs".into(),
            row_id: RowId(row),
        });
        assert_eq!(placed_value(&f, picked), want, "picker");
        let from_panel = Message::Library(LibraryMessage::ComponentsPanelPlace {
            library_path: f.snxlib.clone(),
            table: "ICs".into(),
            row_id: RowId(row),
        });
        assert_eq!(placed_value(&f, from_panel), want, "Components panel");
    }
}

#[test]
fn a_row_with_no_value_parameter_places_with_its_mpn() {
    let f = fixture_with_parameters("IC", ParamMap::new());
    let picked = Message::Library(LibraryMessage::PlaceLibraryComponent {
        library_path: f.snxlib.clone(),
        table: "ICs".into(),
        row_id: RowId(f.row_id),
    });
    assert_eq!(placed_value(&f, picked), "TWO-1");
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("mkdir");
    for entry in std::fs::read_dir(from).expect("read_dir") {
        let entry = entry.expect("entry");
        let dest = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &dest);
        } else {
            std::fs::copy(entry.path(), &dest).expect("copy");
        }
    }
}

/// 10 kΩ and 4.7 kΩ as the resistor template stores them: a measurement
/// under the template's own `value` spelling.
fn resistances() -> [ParamValue; 2] {
    [10_000.0, 4_700.0].map(|value| ParamValue::Measurement {
        value,
        unit: "ohm".into(),
    })
}

/// A copy of Stock with two more rows on STOCK-R's symbol and footprint,
/// valued as [`resistances`]. STOCK-R itself has no value and no MPN.
fn stock_with_resistor_values() -> (tempfile::TempDir, PathBuf, String, [Uuid; 3]) {
    let tmp = tempfile::tempdir().expect("tempdir");
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/stock-library");
    let dir = tmp.path().join("stock");
    copy_dir(&source, &dir);
    let stock = dir.join("Stock.snxlib");
    let adapter = LocalGitAdapter::open(&stock).expect("open stock copy");
    let (table, bare) = adapter
        .read_row_by_pn(&InternalPn::new("STOCK-R"))
        .expect("STOCK-R");
    let mut ids = [bare.row_id; 3];
    let [ten, four] = resistances();
    for (slot, (pn, value)) in [("STOCK-R-10K", ten), ("STOCK-R-4K7", four)]
        .into_iter()
        .enumerate()
    {
        let mut row = bare.clone();
        row.row_id = Uuid::now_v7();
        row.internal_pn = InternalPn::new(pn);
        row.parameters = ParamMap::from([("value".to_owned(), value)]);
        row.server_revision = None;
        ids[slot + 1] = row.row_id;
        adapter.insert_row(&table, row, "seed").expect("insert");
    }
    (tmp, stock, table, ids)
}

#[test]
fn a_board_part_takes_its_rows_value_else_the_symbol_comment() {
    let (_tmp, stock, table, [bare, ten, four]) = stock_with_resistor_values();
    let reader = LocalGitAdapter::open_to_read(&stock).expect("open");
    let symbol_ref = reader
        .read_row(&table, RowId(bare))
        .expect("row")
        .symbol_ref;
    let comment = reader.get_symbol(symbol_ref.uuid).expect("symbol").comment;
    let [ten_shown, four_shown] = resistances().map(|value| value.display().trim().to_owned());
    for (row, want) in [(ten, ten_shown), (four, four_shown), (bare, comment)] {
        let part = resolve_board_part(&stock, &table, RowId(row), None, &[])
            .unwrap_or_else(|e| panic!("resolve board part: {e:?}"));
        assert_eq!(part.placement.value, want);
    }
}
