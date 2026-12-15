//! #3957: the first step of a board drag builds the drag preview once, at
//! the carry's offset, and draws what a drag that reached that offset in two
//! steps draws.

use signex_types::pcb::Point;

use super::pcb_placement_window_tests::board;
use crate::app::{Message, Signex};
use crate::pcb_canvas::PcbCanvasMsg;
use crate::test_gui::Scene;

/// U1's pad 1, where the drag is pressed.
const PRESS: Point = Point { x: 12.0, y: 10.0 };

fn app() -> (Signex, tempfile::TempDir) {
    let mut scene = Scene::new();
    scene.open_board("a.snxpcb", &board());
    scene.into_parts()
}

fn drag_to(app: &mut Signex, to: Point) {
    let _ = app.update(Message::PcbCanvas(PcbCanvasMsg::FootprintDragged {
        from: PRESS,
        to,
        tolerance_mm: 0.05,
        leaves_tracks: false,
    }));
}

/// What the main canvas draws during the drag: the board under the carry,
/// the carried footprints' scene and their texts.
fn drawn(app: &Signex) -> [String; 3] {
    let canvas = &app.interaction_state.pcb_canvas;
    let scene = canvas.drag_preview_scene().expect("a moving scene");
    [
        format!("{:?}", canvas.active_renderer_snapshot()),
        format!("{scene:?}"),
        format!("{:?}", canvas.drag_preview_texts()),
    ]
}

#[test]
fn the_first_drag_step_builds_the_carried_scene_once() {
    let (mut app, _dir) = app();
    drag_to(&mut app, Point::new(17.0, 15.0));
    let canvas = &app.interaction_state.pcb_canvas;
    assert!(canvas.previews_drag(), "the drag is previewed");
    assert_eq!(canvas.drag_preview_moving_builds(), 1);
}

#[test]
fn the_first_drag_step_draws_what_two_steps_to_the_same_offset_draw() {
    let to = Point::new(17.0, 15.0);
    let (mut one, _one_dir) = app();
    drag_to(&mut one, to);
    let (mut two, _two_dir) = app();
    drag_to(&mut two, PRESS);
    drag_to(&mut two, to);
    let builds = two
        .interaction_state
        .pcb_canvas
        .drag_preview_moving_builds();
    assert_eq!(
        builds, 2,
        "the two-step drag drew the carry at no offset first"
    );
    assert_eq!(drawn(&one), drawn(&two));
}
