//! #3573: a board's pour fills are computed in the render job, off the UI
//! thread; the job `update` builds carries the pours unfilled.

use serde_json::json;
use signex_gfx::scene::Scene;
use signex_types::pcb::Zone;
use signex_types::project::SetupProfile;
use uuid::Uuid;

use super::{Drawing, board_scene};
use crate::app::command::CommandArgs;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::keymap::AppCommandId;

/// The polygons drawn with copper, not only stroked.
fn copper(scene: &Scene) -> usize {
    scene
        .polygons
        .iter()
        .filter(|polygon| polygon.fill_color[3] > 0.0)
        .count()
}

#[test]
fn a_board_render_job_fills_its_pours_off_the_ui_thread() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    let path = dir.path().join("board.snxpcb");
    let mut board = SetupProfile::Standard.pcb(2).new_board();
    let pour: Zone = serde_json::from_value(json!({
        "uuid": Uuid::now_v7(),
        "net": 1,
        "layer": "TopCopper",
        "fill_type": "pour",
        "clearance": 0.3,
        "outline": [
            { "x": 5.0, "y": -10.0 }, { "x": 20.0, "y": -10.0 },
            { "x": 20.0, "y": 20.0 }, { "x": 5.0, "y": 20.0 },
        ],
    }))
    .expect("a pour");
    board.zones.push(pour);
    app.open_pcb_tab(path.clone(), "board.snxpcb".into(), board);

    let command = AppCommandId::new("render_view").expect("a catalog id");
    let operand = format!("document={}", path.display());
    let args = CommandArgs::parse_operands(&command, &[&operand]).expect("operands parse");
    let Ok((job, _)) = app.render_job(&args) else {
        panic!("render_view made no job");
    };
    let Drawing::Board(drawing) = job.drawing else {
        panic!("a board is drawn as a board");
    };
    let pour = drawing
        .snapshot
        .zones
        .iter()
        .find(|zone| zone.fill.is_some())
        .expect("the pour");
    assert!(
        pour.fill.as_ref().is_some_and(Vec::is_empty),
        "the pour was filled while `update` built the job"
    );

    let unfilled = board_scene(drawing.snapshot.clone(), drawing.colors);
    let filled = Drawing::Board(drawing).into_scene();
    assert!(
        copper(&filled) > copper(&unfilled),
        "the job draws the pour's copper"
    );
}
