//! #4129: `read_document` answers how many elements of each kind the whole
//! document holds, whatever the read narrows to or which page it is.

use serde_json::{Value, json};
use uuid::Uuid;

use crate::app::command::queries::tests::{SHEET, answer, app_with, uid};
use crate::app::handlers::menu::export::tests::app_workspace;

/// The fixture sheet: two symbols (a part and a power port, as the read
/// lists them), three wires, a junction, two labels, a note and a sheet
/// symbol.
fn sheet_counts() -> Value {
    json!({
        "symbol": 2, "wire": 3, "junction": 1, "label": 2, "text": 1, "sheet_entry": 1,
    })
}

#[test]
fn a_sheet_counts_each_kind_it_holds_and_leaves_out_the_rest() {
    let mut app = app_with(&[("a.snxsch", SHEET)]);
    let by_id = format!("document={}", uid(SHEET));

    let whole = answer(&mut app, "read_document", &[&by_id]);

    assert_eq!(whole["counts"], sheet_counts(), "{whole}");
    // Each count is the row count of the full read of that kind.
    for (kind, key) in [
        ("symbol", "symbols"),
        ("wire", "wires"),
        ("label", "labels"),
    ] {
        let rows = whole["elements"][key].as_array().expect("rows").len();
        assert_eq!(whole["counts"][kind], rows, "{kind}");
    }
}

#[test]
fn a_narrowed_read_still_counts_every_kind() {
    let mut app = app_with(&[("a.snxsch", SHEET)]);
    let by_id = format!("document={}", uid(SHEET));

    let wires = answer(&mut app, "read_document", &[&by_id, "kinds=wire"]);
    let region = answer(&mut app, "read_document", &[&by_id, "region=25,-5,45,5"]);

    assert_eq!(wires["total"], 3);
    assert_eq!(wires["counts"], sheet_counts(), "{wires}");
    assert_eq!(region["counts"], sheet_counts(), "{region}");
}

#[test]
fn the_counts_do_not_change_between_pages() {
    let mut app = app_with(&[("a.snxsch", SHEET)]);
    let by_id = format!("document={}", uid(SHEET));

    let first = answer(&mut app, "read_document", &[&by_id, "limit=4"]);
    let second = answer(&mut app, "read_document", &[&by_id, "limit=4", "offset=4"]);

    assert_eq!(first["next_offset"], 4);
    assert_eq!(first["counts"], sheet_counts(), "{first}");
    assert_eq!(second["counts"], first["counts"]);
}

#[test]
fn a_board_counts_the_kinds_a_board_takes() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    let board: signex_types::pcb::PcbBoard = serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "outline": [
            {"x": 0.0, "y": 0.0}, {"x": 50.0, "y": 0.0}, {"x": 50.0, "y": 40.0}
        ],
        "layers": [{"id": 0, "name": "TopCopper", "layer_type": "signal"}],
        "footprints": [{
            "uuid": Uuid::from_u128(0x10), "reference": "R1", "value": "10k",
            "footprint_id": "R_0603", "position": {"x": 10.0, "y": 10.0},
            "layer": "TopCopper", "pads": []
        }],
        "segments": [
            {"uuid": Uuid::from_u128(0x20), "layer": "TopCopper",
             "start": {"x": 10.0, "y": 10.0}, "end": {"x": 20.0, "y": 20.0}},
            {"uuid": Uuid::from_u128(0x21), "layer": "TopCopper",
             "start": {"x": 20.0, "y": 20.0}, "end": {"x": 30.0, "y": 20.0}}
        ],
        "vias": [{"uuid": Uuid::from_u128(0x30), "position": {"x": 20.0, "y": 20.0}}]
    }))
    .expect("the fixture board");
    let path = dir.path().join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board.snxpcb".into(), board);
    let document = format!("document={}", path.display());

    let tracks = answer(&mut app, "read_document", &[&document, "kinds=track"]);

    assert_eq!(
        tracks["counts"],
        json!({ "footprint": 1, "track": 2, "via": 1 }),
        "{tracks}"
    );
}
