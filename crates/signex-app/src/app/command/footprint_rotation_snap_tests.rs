//! #3672: `set_footprint_rotation ... snap=true` lands the angle on the
//! board's angle step; with the step Off it is exact, as it is without
//! `snap` or with `snap=false`.

use std::path::{Path, PathBuf};

use signex_types::pcb::PcbBoard;
use signex_types::pcb_options::AngleStep;
use uuid::Uuid;

use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::keymap::AppCommandId;

const R1: Uuid = Uuid::from_u128(7);

/// R1 at (10, 10), not turned, open in its tab, with the board's angle
/// step at `step`.
fn app_with_board(dir: &Path, step: AngleStep) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let path = dir.join("board.snxpcb");
    let mut board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "footprints": [{
            "uuid": R1, "reference": "R1", "position": {"x": 10.0, "y": 10.0},
            "layer": "TopCopper",
            "pads": [{
                "uuid": Uuid::from_u128(0x70), "number": "1", "pad_type": "smd",
                "shape": "rect", "position": {"x": 1.0, "y": 0.0}, "size": {"x": 1.0, "y": 0.5},
                "drill": null, "layers": ["TopCopper"]
            }]
        }]
    }))
    .unwrap();
    board.options.angle_step = step;
    app.open_pcb_tab(path.clone(), "board".into(), board);
    (app, path)
}

/// R1's rotation after `set_footprint_rotation designator=R1` with `extra`.
fn turned(step: AngleStep, extra: &[&str]) -> f64 {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path(), step);
    let document = format!("document={}", path.display());
    let mut operands = vec![document.as_str(), "designator=R1"];
    operands.extend_from_slice(extra);
    let command = AppCommandId::new("set_footprint_rotation").unwrap();
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    let answer = match app.run_headless_command_in_test(&command, args).0 {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("not answered: {other:?}"),
    };
    let board = app.document_state.pcb_board(&path).expect("board");
    let r1 = board.footprints.iter().find(|f| f.uuid == R1);
    let rotation = r1.expect("R1 on the board").rotation;
    assert_eq!(answer["rotation"], rotation, "the answer is R1 as it is");
    rotation
}

#[test]
fn snap_true_rounds_to_the_board_step() {
    assert_eq!(turned(AngleStep::Deg15, &["degrees=37", "snap=true"]), 30.0);
    assert_eq!(
        turned(AngleStep::Deg45, &["degrees=-30", "snap=true"]),
        315.0
    );
    let wrapped = turned(AngleStep::Deg15, &["degrees=359", "snap=true"]);
    assert_eq!(wrapped.to_bits(), 0.0f64.to_bits());
}

#[test]
fn snap_true_with_the_step_off_is_exact() {
    assert_eq!(turned(AngleStep::Off, &["degrees=37", "snap=true"]), 37.0);
}

#[test]
fn without_snap_or_with_snap_false_the_angle_is_exact() {
    assert_eq!(turned(AngleStep::Deg15, &["degrees=37"]), 37.0);
    assert_eq!(
        turned(AngleStep::Deg15, &["degrees=37", "snap=false"]),
        37.0
    );
}
