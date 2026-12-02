//! #3476 (Caner, 2026-12-02): a schematic offers mm / mils / inch, a board
//! mm / mils / µm. The unit is one app-wide choice that a document whose set
//! lacks it reads as mm.

use std::path::PathBuf;

use signex_types::coord::Unit;
use signex_types::measure::{length_field_text, parse_length_field_mm};
use signex_types::pcb::PcbBoard;
use signex_types::schematic::SchematicSheet;
use uuid::Uuid;

use crate::app::Signex;
use crate::panels::pcb_board_properties::shown_unit;

fn board() -> PcbBoard {
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 1.27},
        "outline": [],
        "layers": [{"id": 0, "name": "TopCopper", "layer_type": "signal"}],
        "nets": [],
        "footprints": []
    }))
    .expect("the fixture board")
}

fn with_schematic(unit: Unit) -> Signex {
    let (mut app, _task) = Signex::new();
    app.ui_state.unit = unit;
    let file = format!("units-{}.snxsch", Uuid::now_v7());
    app.open_schematic_tab(PathBuf::from(file), "units".into(), SchematicSheet::default());
    app
}

fn with_board(unit: Unit) -> Signex {
    let (mut app, _task) = Signex::new();
    app.ui_state.unit = unit;
    let file = format!("units-{}.snxpcb", Uuid::now_v7());
    app.open_pcb_tab(PathBuf::from(file), "units".into(), board());
    app
}

#[test]
fn each_editor_names_its_set() {
    let (app, _task) = Signex::new();
    assert_eq!(app.active_unit_set(), None, "no document, no control");
    assert_eq!(with_schematic(Unit::Mm).active_unit_set(), Some(&Unit::SCHEMATIC[..]));
    assert_eq!(with_board(Unit::Mm).active_unit_set(), Some(&Unit::BOARD[..]));
}

/// A saved µm (the `unit` key of prefs.json, the only place a unit is kept;
/// neither `.snxsch` nor `.snxpcb` stores one) still loads without error and
/// a schematic reads it as mm.
#[test]
fn a_schematic_last_used_in_micrometres_opens_in_mm() {
    let saved = serde_json::json!({"unit": "micrometer"});
    let loaded = crate::fonts::read_unit_pref_from(Some(&saved));
    assert_eq!(loaded, Unit::Micrometer, "the old value still parses");

    let app = with_schematic(loaded);
    assert_eq!(app.ui_state.unit, Unit::Mm);
}

#[test]
fn a_schematic_keeps_the_units_it_offers() {
    for unit in Unit::SCHEMATIC {
        assert_eq!(with_schematic(unit).ui_state.unit, unit);
    }
}

#[test]
fn the_schematic_cycle_is_mm_mils_inch_and_never_micrometres() {
    let mut app = with_schematic(Unit::Mm);
    let mut seen = Vec::new();
    for _ in 0..4 {
        let _task = app.handle_unit_cycle_request();
        seen.push(app.ui_state.unit);
    }
    assert_eq!(seen, [Unit::Mil, Unit::Inch, Unit::Mm, Unit::Mil]);
}

#[test]
fn a_board_keeps_micrometres_and_reads_inch_as_mm() {
    assert_eq!(with_board(Unit::Micrometer).ui_state.unit, Unit::Micrometer);
    assert_eq!(with_board(Unit::Inch).ui_state.unit, Unit::Mm);
}

#[test]
fn the_board_cycle_is_mm_mils_micrometres() {
    let mut app = with_board(Unit::Mm);
    let mut seen = Vec::new();
    for _ in 0..4 {
        let _task = app.handle_unit_cycle_request();
        seen.push(app.ui_state.unit);
    }
    assert_eq!(seen, [Unit::Mil, Unit::Micrometer, Unit::Mm, Unit::Mil]);
}

/// Micrometres reach the board's length fields: shown and typed in µm.
#[test]
fn micrometres_drive_a_board_length_field() {
    let unit = shown_unit(with_board(Unit::Micrometer).ui_state.unit);
    assert_eq!(unit, Unit::Micrometer);
    assert_eq!(length_field_text(1.27, unit), "1270.0");
    let mm = parse_length_field_mm("1270", unit).expect("a length");
    assert!((mm - 1.27).abs() < 1e-9, "{mm}");
}

#[test]
fn the_board_panel_reads_inch_as_mm() {
    assert_eq!(shown_unit(Unit::Inch), Unit::Mm);
    assert_eq!(shown_unit(Unit::Mil), Unit::Mil);
}
