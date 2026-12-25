//! A board read and a DRC finding answer in the edit frame (from the board
//! origin, Y up), the frame `set_footprint_position` takes, for a board
//! whose origin is not at the model's zero. See `docs/CLI.md`, "Board
//! coordinates".

use std::path::Path;

use serde_json::{Value, json};
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_origin::BoardOrigin;
use uuid::Uuid;

use crate::app::Signex;
use crate::app::command::project_name_tests::project_app;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::keymap::AppCommandId;

use super::check_drc_tests::{BOARD, report, sample_board, write_board};

const R1: u128 = 0x10;

/// The outline (0, 40)-(50, 80) with its origin at (0, 80), as a new board
/// has it: R1 at (10, 70), a track (10, 70)-(20, 60) and a via at (20, 60).
fn board() -> PcbBoard {
    let mut board: PcbBoard = serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "outline": [
            {"x": 0.0, "y": 40.0}, {"x": 50.0, "y": 40.0},
            {"x": 50.0, "y": 80.0}, {"x": 0.0, "y": 80.0}
        ],
        "layers": [{"id": 0, "name": "TopCopper", "layer_type": "signal"}],
        "footprints": [{
            "uuid": Uuid::from_u128(R1), "reference": "R1", "value": "10k",
            "footprint_id": "R_0603", "position": {"x": 10.0, "y": 70.0},
            "layer": "TopCopper",
            "pads": [{"uuid": Uuid::from_u128(0x11), "number": "1", "pad_type": "smd",
                      "shape": "rect", "position": {"x": 0.0, "y": 0.0},
                      "size": {"x": 1.0, "y": 1.0}, "drill": null,
                      "layers": ["TopCopper"], "net": null}]
        }],
        "segments": [{"uuid": Uuid::from_u128(0x20), "layer": "TopCopper",
                      "start": {"x": 10.0, "y": 70.0}, "end": {"x": 20.0, "y": 60.0}}],
        "vias": [{"uuid": Uuid::from_u128(0x30), "position": {"x": 20.0, "y": 60.0}}]
    }))
    .expect("the fixture board");
    board.options.origin = BoardOrigin::new(Point::new(0.0, 80.0));
    board
}

fn answered(app: &mut Signex, id: &str, operands: &[&str]) -> Value {
    let command = AppCommandId::new(id).expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
    match app.run_headless_command_in_test(&command, args).0 {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("{id} not answered: {other:?}"),
    }
}

fn open_board(dir: &tempfile::TempDir) -> (Signex, std::path::PathBuf) {
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    let path = dir.path().join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board.snxpcb".into(), board());
    (app, path)
}

fn document(path: &Path) -> String {
    format!("document={}", path.display())
}

#[test]
fn read_document_answers_a_board_in_the_edit_frame() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open_board(&dir);
    let read = answered(&mut app, "read_document", &[&document(&path)]);
    assert_eq!(read["header"]["outline"][2], json!({"x": 50.0, "y": 0.0}));
    assert_eq!(
        read["elements"]["footprints"][0]["position"],
        json!({"x": 10.0, "y": 10.0}),
        "the point set_footprint_position takes: {read}"
    );
    assert_eq!(
        read["elements"]["segments"][0]["end"],
        json!({"x": 20.0, "y": 20.0})
    );
    assert_eq!(
        read["elements"]["vias"][0]["position"],
        json!({"x": 20.0, "y": 20.0})
    );
    // `region` reads the same frame.
    let near = answered(
        &mut app,
        "read_document",
        &[&document(&path), "kinds=via", "region=15,15,25,25"],
    );
    assert_eq!(near["total"], 1, "{near}");
    // Only the answer moved: the board keeps its stored points.
    let stored = app.document_state.pcb_board(&path).expect("open");
    assert_eq!(stored.footprints[0].position, Point::new(10.0, 70.0));
}

#[test]
fn resolve_answers_a_footprint_in_the_edit_frame() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _path) = open_board(&dir);
    let id = format!("id={}", Uuid::from_u128(R1));
    let found = answered(&mut app, "resolve", &[&id]);
    assert_eq!(found["element"]["position"], json!([10.0, 10.0]), "{found}");
}

#[test]
fn find_items_answers_board_points_in_the_edit_frame() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open_board(&dir);
    let found = answered(&mut app, "find_items", &[&document(&path), "kind=via"]);
    assert_eq!(found["count"], 1, "{found}");
    assert_eq!(
        found["elements"][0]["position"],
        json!([20.0, 20.0]),
        "{found}"
    );
    let tracks = answered(&mut app, "find_items", &[&document(&path), "kind=track"]);
    let track = &tracks["elements"][0];
    assert_eq!(track["position"], json!([10.0, 10.0]), "{tracks}");
    assert_eq!(track["end"], json!([20.0, 20.0]), "{tracks}");
}

/// The sample board is a new board, its origin at (0, 80): the clearance
/// between GND (y = 0) and VCC (y = 0.35) is at stored y = 0.175, which is
/// 79.825 mm above the origin.
#[test]
fn a_drc_finding_is_placed_in_the_edit_frame() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let path = dir.path().join(BOARD);
    let board = sample_board();
    assert_eq!(board.options.origin.at, Point::new(0.0, 80.0));
    write_board(&path, board);
    app.document_state.projects[0].data.pcb_file = Some(BOARD.into());
    let answer = report(&mut app, &path, &[]);
    let clearance = (answer["findings"].as_array().expect("findings").iter())
        .find(|f| f["rule"] == "builtin::clearance")
        .expect("the clearance finding");
    let at = &clearance["evidence"]["at"];
    let (x, y) = (at[0].as_f64().unwrap(), at[1].as_f64().unwrap());
    assert!((0.0..=10.0).contains(&x), "{at}");
    assert!((y - 79.825).abs() < 1e-9, "{at}");
}
