//! #3957: the first step of a board drag builds the drag preview once, at
//! the carry's offset, and draws what a drag that reached that offset in two
//! steps draws. The pour fills the ratsnest keeps, each refilled from the
//! last, stay those of a full fill through a drag, its drop, undo and redo.

use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use super::pcb_placement_window_tests::board;
use crate::app::{EditMsg, Message, Signex, land_board_work};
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

/// U1 at (10, 10) with a net-1 pad at (8, 10) and a net-2 pad at (12, 10)
/// on the top; a net-1 pour over the whole top, a net-2 pour of a higher
/// priority over (20..30, 5..15) that the net-1 pour clears, and a net-1
/// pour on the bottom.
fn poured_board() -> PcbBoard {
    let pad = |n: u128, x: f64, net: u32| {
        serde_json::json!({
            "uuid": Uuid::from_u128(n), "number": n.to_string(), "pad_type": "smd",
            "shape": "rect", "position": {"x": x, "y": 0.0}, "size": {"x": 1.0, "y": 1.0},
            "drill": null, "layers": ["TopCopper"], "net": {"number": net, "name": net.to_string()}
        })
    };
    let pour = |n: u128, net: u32, layer: &str, priority: u32, [x0, y0, x1, y1]: [f64; 4]| {
        serde_json::json!({
            "uuid": Uuid::from_u128(n), "net": net, "net_name": net.to_string(),
            "layer": layer, "fill_type": "pour", "priority": priority,
            "outline": [{"x": x0, "y": y0}, {"x": x1, "y": y0}, {"x": x1, "y": y1}, {"x": x0, "y": y1}]
        })
    };
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "thickness": 1.6,
        "layers": [
            {"id": 0, "name": "TopCopper", "layer_type": "signal"},
            {"id": 31, "name": "BottomCopper", "layer_type": "signal"},
        ],
        "nets": [{"number": 1, "name": "1"}, {"number": 2, "name": "2"}],
        "footprints": [{
            "uuid": Uuid::from_u128(0x10), "reference": "U1", "position": {"x": 10.0, "y": 10.0},
            "rotation": 0.0, "layer": "TopCopper",
            "pads": [pad(0x11, -2.0, 1), pad(0x12, 2.0, 2)]
        }],
        "zones": [
            pour(0x21, 1, "TopCopper", 0, [0.0, 0.0, 40.0, 20.0]),
            pour(0x22, 2, "TopCopper", 5, [20.0, 5.0, 30.0, 15.0]),
            pour(0x23, 1, "BottomCopper", 0, [0.0, 0.0, 40.0, 20.0]),
        ],
    }))
    .unwrap()
}

/// The ratsnest's fills equal a full fill of the board shown.
fn assert_full_fills(app: &Signex, step: &str) {
    let board = app.active_pcb().expect("the board");
    let kept = app.interaction_state.pcb_ratsnest.zone_fills();
    assert_eq!(*kept, pcb_geom::zone_fills(board), "after {step}");
}

#[test]
fn the_kept_fills_equal_a_full_fill_through_drag_drop_undo_and_redo() {
    let mut scene = Scene::new();
    scene.open_board("poured.snxpcb", &poured_board());
    let (mut app, _dir) = scene.into_parts();
    land_board_work(&mut app);
    assert_full_fills(&app, "opening");
    let (from, to) = (Point::new(8.0, 10.0), Point::new(25.0, 10.0));
    let _ = app.update(Message::PcbCanvas(PcbCanvasMsg::FootprintDragged {
        from,
        to,
        tolerance_mm: 0.05,
        leaves_tracks: false,
    }));
    assert_full_fills(&app, "the drag step");
    let _ = app.update(Message::PcbCanvas(PcbCanvasMsg::FootprintDropped {
        from,
        to,
    }));
    let moved = app.active_pcb().expect("the board").footprints[0].position;
    assert_ne!(moved, Point::new(10.0, 10.0), "the drop moved U1");
    land_board_work(&mut app);
    assert_full_fills(&app, "the drop");
    let _ = app.update(Message::Edit(EditMsg::Undo));
    let back = app.active_pcb().expect("the board").footprints[0].position;
    assert_eq!(back, Point::new(10.0, 10.0), "undo put U1 back");
    land_board_work(&mut app);
    assert_full_fills(&app, "undo");
    let _ = app.update(Message::Edit(EditMsg::Redo));
    assert_eq!(
        app.active_pcb().expect("the board").footprints[0].position,
        moved
    );
    land_board_work(&mut app);
    assert_full_fills(&app, "redo");
}
