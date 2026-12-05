//! #3573: a board's pour fills are computed in the render job, off the UI
//! thread; the job `update` builds carries the pours unfilled.

use serde_json::json;
use signex_gfx::scene::Scene;
use signex_renderer::scene_svg::{SceneSvgOptions, scene_extent_mm};
use signex_types::pcb::Zone;
use signex_types::project::SetupProfile;
use uuid::Uuid;

use super::{BoardDrawing, Drawing, board_scene};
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

/// The board drawing `render_view` hands its job for an open board with one
/// pour and no `region`, and the job's page colour.
fn board_with_a_pour() -> (Box<BoardDrawing>, [f32; 4]) {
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
    (drawing, job.ground)
}

#[test]
fn a_board_render_job_fills_its_pours_off_the_ui_thread() {
    let (drawing, _) = board_with_a_pour();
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

/// Without `region`, `update` frames a board by its scene without the pour
/// fills; the copper the job then draws must not reach past that frame, or
/// an auto-framed render would crop it.
#[test]
fn the_unfilled_board_extent_equals_the_filled_one() {
    let (drawing, ground) = board_with_a_pour();
    let options = SceneSvgOptions::new(ground);
    let unfilled = board_scene(drawing.snapshot.clone(), drawing.colors);
    let drawing = Drawing::Board(drawing);
    let framed = drawing.extent_mm(&options);
    let filled = drawing.into_scene();
    assert!(
        copper(&filled) > copper(&unfilled),
        "the pour has copper, so the two scenes differ"
    );
    assert!(framed.is_some(), "the board draws something");
    assert_eq!(
        framed,
        scene_extent_mm(&filled, &options),
        "the extent taken without the fills is the drawn one"
    );
}
