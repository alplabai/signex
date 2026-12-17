//! #3611 — the Diameter and Radial tools on a pad through the app: one
//! click on a round pad's rim or its drill places the dimension as one
//! undo step, and a click on a pad that is not round adds nothing and its
//! note names pads and holes.

use std::path::{Path, PathBuf};

use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_dimension::BoardDimension;
use signex_types::pcb_dimension_kind::DimensionKind;
use uuid::Uuid;

use super::tests::{board_of, click, grid_only, live, undo};
use crate::app::Signex;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::pcb_tools::BoardPlaceTool;

const ROUND: Uuid = Uuid::from_u128(0x21);

/// A 0.05 mm grid; U1 at (10, 10) with a round through pad (1.6 mm, drill
/// 0.8) at its origin and a rectangular SMD pad at (3, 0).
fn board() -> PcbBoard {
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 0.05, "trace_width": 0.3},
        "footprints": [{
            "uuid": Uuid::from_u128(0x20), "reference": "U1",
            "position": {"x": 10.0, "y": 10.0}, "layer": "TopCopper",
            "pads": [
                {"uuid": ROUND, "number": "1", "pad_type": "thru", "shape": "circle",
                 "position": {"x": 0.0, "y": 0.0}, "size": {"x": 1.6, "y": 1.6},
                 "drill": {"diameter": 0.8}, "layers": ["TopCopper", "BottomCopper"],
                 "net": null},
                {"uuid": Uuid::from_u128(0x22), "number": "2", "pad_type": "smd",
                 "shape": "rect", "position": {"x": 3.0, "y": 0.0},
                 "size": {"x": 1.0, "y": 0.6}, "drill": null, "layers": ["TopCopper"],
                 "net": null}
            ]
        }]
    }))
    .unwrap()
}

fn armed(dir: &Path, kind: DimensionKind) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    let path = dir.join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board());
    grid_only(&mut app);
    app.arm_board_tool(BoardPlaceTool::Dimension(kind));
    (app, path)
}

fn placed(app: &Signex, path: &Path) -> Vec<BoardDimension> {
    board_of(app, path).free.dimensions.clone()
}

fn note(app: &Signex) -> Option<String> {
    app.own_board_tool()
        .and_then(|session| session.note.clone())
}

fn close(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6
}

#[test]
fn a_diameter_on_a_round_pad_and_a_radial_on_its_drill_take_one_click_each() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = armed(dir.path(), DimensionKind::Diameter);
    let before = live(&app, &path);
    click(&mut app, 10.9, 10.0);
    let dims = placed(&app, &path);
    assert_eq!(dims.len(), 1, "one click places it");
    assert_eq!(dims[0].measures, Some(ROUND));
    assert_eq!(dims[0].value_text(), "⌀1.60mm");
    assert!(close(dims[0].start, Point::new(10.0, 10.0)));
    undo(&mut app);
    assert_eq!(live(&app, &path), before, "one undo step");

    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = armed(dir.path(), DimensionKind::Radial);
    click(&mut app, 10.45, 10.0);
    let dims = placed(&app, &path);
    assert_eq!(dims.len(), 1, "one click places it");
    assert_eq!(dims[0].value_text(), "R0.40mm", "the drill's radius");
    assert!(close(dims[0].start, Point::new(10.0, 10.0)));
}

#[test]
fn a_click_on_a_pad_that_is_not_round_adds_nothing_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = armed(dir.path(), DimensionKind::Diameter);
    click(&mut app, 13.5, 10.0);
    assert!(placed(&app, &path).is_empty(), "a rectangle has no circle");
    let said = note(&app).expect("said why");
    assert!(said.contains("pad"), "{said}");
    assert!(said.contains("hole"), "{said}");
}
