//! #1653 — the bundled stock library ships placeable component rows.
//! Without them the Components panel showed `Stock (0)` and a new user
//! could place nothing. These tests open the committed `Stock.snxlib`
//! through the real adapter, exactly as the app mounts it.

use std::collections::BTreeSet;
use std::path::PathBuf;

use signex_library::adapter::LibraryAdapter;
use signex_library::adapters::local_git::LocalGitAdapter;
use signex_library::{ComponentRow, LifecycleState, hash_row_content};
use signex_sketch::entity::EntityKind;

fn stock_file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/stock-library/Stock.snxlib")
}

fn open_stock() -> LocalGitAdapter {
    LocalGitAdapter::open(stock_file()).expect("Stock.snxlib opens")
}

/// Every stock row. Asserts the table is not empty, so a check over the
/// rows can never pass vacuously against a library with no rows.
fn stock_rows(adapter: &LocalGitAdapter) -> Vec<ComponentRow> {
    let rows: Vec<ComponentRow> = adapter
        .iter_rows()
        .expect("read stock rows")
        .into_iter()
        .map(|(_, row)| row)
        .collect();
    assert!(!rows.is_empty(), "Stock.snxlib ships no component rows");
    rows
}

#[test]
fn stock_library_lists_one_placeable_row_per_non_power_symbol() {
    let rows = stock_rows(&open_stock());
    // Rows may be added in Signex (#1892), never removed: the 34 shipped
    // rows' ids are pinned in stock_library_determinism.rs.
    assert!(rows.len() >= 34, "the 34 shipped rows are present");
    for pn in [
        "STOCK-R",
        "STOCK-C",
        "STOCK-L",
        "STOCK-D",
        "STOCK-LED",
        "STOCK-74HC00",
    ] {
        assert!(
            rows.iter().any(|r| r.internal_pn.as_str() == pn),
            "{pn} is missing"
        );
    }
    let pns: BTreeSet<_> = rows.iter().map(|r| r.internal_pn.as_str()).collect();
    assert_eq!(pns.len(), rows.len(), "internal_pn is unique");
    for row in &rows {
        assert_eq!(row.state, LifecycleState::Released, "{}", row.internal_pn);
        assert!(
            !row.description.is_empty(),
            "{} has no description",
            row.internal_pn
        );
        assert!(
            !row.is_symbol_unbound(),
            "{} has no symbol",
            row.internal_pn
        );
    }
}

#[test]
fn every_row_ref_resolves_to_a_bundled_file_and_pins_match_pads() {
    let adapter = open_stock();
    let library_id = adapter.library_id();
    for row in stock_rows(&adapter) {
        let pn = row.internal_pn.to_string();
        assert_eq!(row.symbol_ref.library_id, library_id, "{pn} symbol library");
        let symbol = adapter
            .get_symbol(row.symbol_ref.uuid)
            .unwrap_or_else(|e| panic!("{pn}: symbol does not resolve: {e}"));
        let Some(fp_ref) = row.footprint_ref else {
            assert!(row.footprint_version.is_empty(), "{pn}");
            continue;
        };
        assert_eq!(fp_ref.library_id, library_id, "{pn} footprint library");
        let footprint = adapter
            .get_footprint(fp_ref.uuid)
            .unwrap_or_else(|e| panic!("{pn}: footprint does not resolve: {e}"));
        let pads: BTreeSet<String> = footprint
            .sketch
            .iter()
            .flat_map(|s| &s.entities)
            .filter(|e| matches!(e.kind, EntityKind::Point { .. }))
            .filter_map(|e| e.pad.as_ref().map(|p| p.number.clone()))
            .collect();
        let pins: BTreeSet<String> = symbol.pins.iter().map(|p| p.number.clone()).collect();
        assert_eq!(pins, pads, "{pn}: pin numbers must equal pad numbers");
        assert!(
            row.pin_map_overrides.is_empty(),
            "{pn}: 1:1 map needs no overrides"
        );
    }
}

#[test]
fn every_row_content_hash_verifies() {
    for row in stock_rows(&open_stock()) {
        assert_eq!(
            hash_row_content(&row).expect("hash"),
            row.content_hash,
            "{} content_hash is stale",
            row.internal_pn
        );
    }
}

/// #1961 — a placed stock symbol draws pin text on the sheet. Two-terminal
/// parts and diodes draw none, transistors draw only pin numbers (names
/// would sit on the transistor graphics), and an IC draws numbers and names.
#[test]
fn placed_stock_parts_show_the_pin_text_a_schematic_expects() {
    use signex_types::schematic::{PinLabelKind, Symbol, lower_pin_labels};
    let adapter = open_stock();
    let rows = stock_rows(&adapter);
    let kinds = |pn: &str| -> Vec<PinLabelKind> {
        let row = rows
            .iter()
            .find(|r| r.internal_pn.as_str() == pn)
            .unwrap_or_else(|| panic!("{pn} row"));
        let symbol = adapter.get_symbol(row.symbol_ref.uuid).expect("symbol");
        let lib = symbol.to_lib_symbol(format!("Stock:{pn}"));
        let placed = Symbol {
            lib_id: lib.id.clone(),
            ..Symbol::default()
        };
        lower_pin_labels(&lib, &placed)
            .iter()
            .map(|l| l.kind)
            .collect()
    };
    for pn in [
        "STOCK-R",
        "STOCK-C",
        "STOCK-C_Polarized",
        "STOCK-L",
        "STOCK-D",
        "STOCK-D_Zener",
        "STOCK-D_Schottky",
        "STOCK-LED",
        "STOCK-Crystal",
        "STOCK-Fuse",
        "STOCK-Ferrite",
    ] {
        assert!(kinds(pn).is_empty(), "{pn} draws pin text: {:?}", kinds(pn));
    }
    for pn in ["STOCK-Q_NPN", "STOCK-Q_PNP", "STOCK-Q_NMOS", "STOCK-Q_PMOS"] {
        let got = kinds(pn);
        assert_eq!(got.len(), 3, "{pn}: {got:?}");
        assert!(got.iter().all(|k| *k == PinLabelKind::Number), "{pn}");
    }
    let ic = kinds("STOCK-IC_Generic");
    assert!(ic.contains(&PinLabelKind::Number) && ic.contains(&PinLabelKind::Name));
}

/// #2468, #2479 — the polarised capacitor and the transistors place with a
/// footprint, a logic part shows its value, and every stock row has a
/// footprint (#3285 released the last held lands).
#[test]
fn discrete_stock_parts_have_a_footprint_and_logic_parts_a_value() {
    use signex_library::ParamValue;
    let adapter = open_stock();
    let rows = stock_rows(&adapter);
    let row = |pn: &str| {
        rows.iter()
            .find(|r| r.internal_pn.as_str() == pn)
            .unwrap_or_else(|| panic!("{pn} row"))
    };
    let footprint_name = |pn: &str| {
        let fp_ref = row(pn)
            .footprint_ref
            .as_ref()
            .unwrap_or_else(|| panic!("{pn} has no footprint"));
        adapter.get_footprint(fp_ref.uuid).expect("footprint").name
    };
    assert_eq!(footprint_name("STOCK-C_Polarized"), "Chip-0805-Polarised");
    for pn in ["STOCK-Q_NPN", "STOCK-Q_PNP", "STOCK-Q_NMOS", "STOCK-Q_PMOS"] {
        assert_eq!(footprint_name(pn), "SOT-23", "{pn}");
    }
    assert_eq!(
        row("STOCK-74HC00").parameters.get("value"),
        Some(&ParamValue::Text("74HC00".into()))
    );
    assert!(!row("STOCK-R").parameters.contains_key("value"), "generic");

    // #2479, #3285: every stock row has a footprint.
    for r in &rows {
        assert!(
            r.footprint_ref.is_some(),
            "{} has no footprint",
            r.internal_pn
        );
    }
    for pn in [
        "STOCK-74HC00",
        "STOCK-74HC02",
        "STOCK-74HC04",
        "STOCK-74HC08",
        "STOCK-74HC14",
        "STOCK-74HC32",
        "STOCK-74HC86",
    ] {
        assert_eq!(footprint_name(pn), "SOIC-14", "{pn}");
    }
    assert_eq!(footprint_name("STOCK-Crystal"), "Crystal-HC49-SMD");
    assert_eq!(
        footprint_name("STOCK-Screw_1x02"),
        "TerminalBlock-1x02-P5.08mm"
    );
    assert_eq!(footprint_name("STOCK-Conn_2x05"), "PinHeader-2x05-P2.54mm");
}

/// #3285 — a row on a datasheet-derived land names the land's data sheet as
/// its document and in its description: part, maker, document, revision.
#[test]
fn datasheet_derived_rows_name_their_land_source() {
    let rows = stock_rows(&open_stock());
    let row = |pn: &str| {
        rows.iter()
            .find(|r| r.internal_pn.as_str() == pn)
            .unwrap_or_else(|| panic!("{pn} row"))
    };
    for pn in [
        "STOCK-74HC00",
        "STOCK-Conn_1x02",
        "STOCK-Conn_2x10",
        "STOCK-Screw_1x03",
        "STOCK-Crystal",
    ] {
        let r = row(pn);
        assert!(!r.datasheet.is_empty(), "{pn}: no land document");
        assert!(r.datasheet_label.starts_with("Land: "), "{pn}");
        assert!(r.description.contains(&r.datasheet_label), "{pn}");
    }
    // The crystal's 3225 alternate names its own data sheet too.
    assert_eq!(row("STOCK-Crystal").more_datasheets.len(), 1);
}

/// #2468 — a stock footprint opens described: SOIC-8 names itself and the
/// designator a part on it takes.
#[test]
fn stock_soic8_is_described() {
    let adapter = open_stock();
    let soic = adapter
        .list_footprints()
        .expect("list footprints")
        .into_iter()
        .find(|s| s.name == "SOIC-8")
        .expect("SOIC-8");
    let fp = adapter.get_footprint(soic.uuid).expect("SOIC-8 loads");
    assert!(!fp.description.is_empty(), "SOIC-8 has no description");
    assert_eq!(fp.default_designator, "U?");
}
