//! #3476 (Caner, 2026-12-02): a schematic offers mm / mils / inch, a board
//! mm / mils / µm. Each family remembers its own unit, so a tab switch never
//! loses a pick; a unit a family's set lacks reads as mm.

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

/// An app whose families remember `schematic` and `board`, nothing open.
fn app_remembering(schematic: Unit, board: Unit) -> Signex {
    let (mut app, _task) = Signex::new();
    app.ui_state.schematic_unit = schematic;
    app.ui_state.board_unit = board;
    app
}

fn open_schematic(app: &mut Signex) -> usize {
    let file = format!("units-{}.snxsch", Uuid::now_v7());
    app.open_schematic_tab(
        PathBuf::from(file),
        "units".into(),
        SchematicSheet::default(),
    );
    app.document_state.active_tab
}

fn open_board(app: &mut Signex) -> usize {
    let file = format!("units-{}.snxpcb", Uuid::now_v7());
    app.open_pcb_tab(PathBuf::from(file), "units".into(), board());
    app.document_state.active_tab
}

fn switch_to(app: &mut Signex, tab: usize) {
    app.document_state.active_tab = tab;
    app.sync_active_tab();
}

fn with_schematic(unit: Unit) -> Signex {
    let mut app = app_remembering(unit, Unit::Mm);
    open_schematic(&mut app);
    app
}

fn with_board(unit: Unit) -> Signex {
    let mut app = app_remembering(Unit::Mm, unit);
    open_board(&mut app);
    app
}

#[test]
fn each_editor_names_its_set() {
    let (app, _task) = Signex::new();
    assert_eq!(app.active_unit_set(), None, "no document, no control");
    assert_eq!(
        with_schematic(Unit::Mm).active_unit_set(),
        Some(&Unit::SCHEMATIC[..])
    );
    assert_eq!(
        with_board(Unit::Mm).active_unit_set(),
        Some(&Unit::BOARD[..])
    );
}

/// The unit lives only in prefs.json, `unit` for the schematic family and
/// `board_unit` for the board family; neither `.snxsch` nor `.snxpcb` stores
/// one. A file with only `unit` seeds both, and a key an older build does not
/// know is ignored.
#[test]
fn a_prefs_file_with_only_unit_seeds_both_families() {
    let read = |json: serde_json::Value| {
        (
            crate::fonts::read_schematic_unit_pref_from(Some(&json)),
            crate::fonts::read_board_unit_pref_from(Some(&json)),
        )
    };
    assert_eq!(
        read(serde_json::json!({"unit": "micrometer"})),
        (Unit::Mm, Unit::Micrometer),
        "µm stays the board's, reads as mm on a schematic"
    );
    assert_eq!(
        read(serde_json::json!({"unit": "inch"})),
        (Unit::Inch, Unit::Mm)
    );
    assert_eq!(
        read(serde_json::json!({"unit": "mil"})),
        (Unit::Mil, Unit::Mil)
    );
    assert_eq!(
        read(serde_json::json!({"unit": "micrometer", "board_unit": "mil"})),
        (Unit::Mm, Unit::Mil),
        "the board key wins once written"
    );
    assert_eq!(read(serde_json::json!({})), (Unit::Mm, Unit::Mm));
    assert_eq!(
        crate::fonts::read_board_unit_pref_from(None),
        Unit::Mm,
        "no file"
    );
}

/// A prefs file written by this build still holds `unit` for an older one.
#[test]
fn the_board_unit_is_written_beside_unit_without_clobbering_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("prefs.json");
    crate::fonts::write_unit_pref_at(&path, Unit::Inch);
    crate::fonts::write_board_unit_pref_at(&path, Unit::Micrometer);
    assert_eq!(crate::fonts::read_unit_pref_at(&path), Unit::Inch);
    assert_eq!(
        crate::fonts::read_board_unit_pref_at(&path),
        Unit::Micrometer
    );
}

/// A schematic last used in µm opens in mm, nothing else changed.
#[test]
fn a_schematic_last_used_in_micrometres_opens_in_mm() {
    let saved = serde_json::json!({"unit": "micrometer"});
    let schematic = crate::fonts::read_schematic_unit_pref_from(Some(&saved));
    let board = crate::fonts::read_board_unit_pref_from(Some(&saved));
    let mut app = app_remembering(schematic, board);
    open_schematic(&mut app);
    assert_eq!(app.ui_state.unit, Unit::Mm);
    assert_eq!(app.ui_state.board_unit, Unit::Micrometer);

    // Even a µm left in the schematic slot reads as mm.
    let app = with_schematic(Unit::Micrometer);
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

/// Micrometres picked on a board survive a visit to a schematic, and Ctrl+Q
/// there moves only the schematic's unit.
#[test]
fn a_tab_switch_keeps_each_familys_pick() {
    let mut app = app_remembering(Unit::Mm, Unit::Mm);
    let board_tab = open_board(&mut app);
    let _task = app.set_unit(Unit::Micrometer);
    assert_eq!(app.ui_state.unit, Unit::Micrometer);
    assert_eq!(app.ui_state.board_unit, Unit::Micrometer);
    assert_eq!(
        app.ui_state.schematic_unit,
        Unit::Mm,
        "the schematic's is untouched"
    );

    let schematic_tab = open_schematic(&mut app);
    assert_eq!(
        app.ui_state.unit,
        Unit::Mm,
        "the schematic reads its own unit"
    );
    assert_eq!(app.active_unit_set(), Some(&Unit::SCHEMATIC[..]));

    let _task = app.handle_unit_cycle_request();
    assert_eq!(app.ui_state.unit, Unit::Mil);
    assert_eq!(app.ui_state.schematic_unit, Unit::Mil);
    assert_eq!(
        app.ui_state.board_unit,
        Unit::Micrometer,
        "Ctrl+Q left the board's"
    );

    switch_to(&mut app, board_tab);
    assert_eq!(
        app.ui_state.unit,
        Unit::Micrometer,
        "the board's pick is back"
    );
    switch_to(&mut app, schematic_tab);
    assert_eq!(app.ui_state.unit, Unit::Mil);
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
