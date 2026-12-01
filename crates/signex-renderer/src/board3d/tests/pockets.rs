//! #2595: a board sketch cutout that is not through the board is a pocket
//! in 3D and in the STEP file: its own face opens, a floor stays at its
//! depth and the far face is whole. Before, every cutout was cut through.

use signex_types::pcb_sketch::{BoardSketch, PcbCutout, PcbHole};
use signex_types::sketch::attr::PocketSide;

use super::*;

/// The test board with a through cutout at board (2..6, 20..24), a top
/// pocket 0.6 mm deep at (14..18, 20..24) and a bottom pocket 0.4 mm deep
/// at (44..48, 2..6).
fn pocketed() -> PcbBoard {
    let square = |x: f64, y: f64| {
        vec![
            Point::new(x, y),
            Point::new(x + 4.0, y),
            Point::new(x + 4.0, y + 4.0),
            Point::new(x, y + 4.0),
        ]
    };
    let cutout = |n: u128, x: f64, y: f64, depth: Option<f64>, side: PocketSide| PcbCutout {
        uuid: Uuid::from_u128(n),
        boundary: square(x, y),
        edge_radius: 0.0,
        through: depth.is_none(),
        depth,
        side,
    };
    let mut board = board();
    board.sketch = Some(BoardSketch {
        cutouts: vec![
            cutout(90, 2.0, 20.0, None, PocketSide::Top),
            cutout(91, 14.0, 20.0, Some(0.6), PocketSide::Top),
            cutout(92, 44.0, 2.0, Some(0.4), PocketSide::Bottom),
        ],
        ..BoardSketch::default()
    });
    board
}

#[test]
fn a_cutout_not_through_the_board_is_a_pocket_not_an_opening() {
    let features = crate::pcb::PcbSnapshot::from_board(&pocketed()).board_features;
    assert_eq!(features.cutouts.len(), 1, "only the through cutout opens");
    assert_eq!(features.pockets.len(), 2);
    assert_eq!(features.pockets[0].depth_mm, Some(0.6));
    assert!(!features.pockets[0].from_bottom);
    assert!(features.pockets[1].from_bottom);
}

#[test]
fn a_pocket_leaves_a_floor_at_its_depth_and_the_far_face_whole() {
    let scene = scene_of(&pocketed());
    let hit = |at: [f32; 2], z: f32, dir: [f32; 3]| {
        scene
            .scene
            .ray_hit(scene.board.clone(), [at[0], at[1], z], dir)
    };
    // The through cutout lets a ray pass.
    assert_eq!(hit([4.0, -22.0], 10.0, DOWN), None);
    // The top pocket: from above, its floor at 1.6 - 0.6; from below, the
    // whole bottom face.
    let top = [16.0, -22.0];
    assert!(
        hit(top, 10.0, DOWN).is_some_and(|t| close(t, 10.0 - 1.0)),
        "{:?}",
        hit(top, 10.0, DOWN)
    );
    assert!(hit(top, -10.0, UP).is_some_and(|t| t <= 10.0 + 1e-3));
    // The bottom pocket: from below, its floor at 0.4; from above, the
    // whole top face.
    let bottom = [46.0, -4.0];
    assert!(
        hit(bottom, -10.0, UP).is_some_and(|t| close(t, 10.0 + 0.4)),
        "{:?}",
        hit(bottom, -10.0, UP)
    );
    assert!(hit(bottom, 10.0, DOWN).is_some_and(|t| close(t, 10.0 - 1.6)));
}

#[test]
fn a_pocket_with_no_depth_yet_is_not_cut() {
    let mut board = pocketed();
    if let Some(sketch) = board.sketch.as_mut() {
        sketch.cutouts[1].depth = None;
    }
    let scene = scene_of(&board);
    let t = scene
        .scene
        .ray_hit(scene.board.clone(), [16.0, -22.0, 10.0], DOWN);
    assert!(t.is_some_and(|t| close(t, 10.0 - 1.6)), "{t:?}");
}

#[test]
fn the_step_board_cuts_each_pocket_blind_and_stays_one_solid() {
    let board = pocketed();
    let step = board_step(&BoardStepInput {
        board: &board,
        models: &HashMap::new(),
        schema: StepSchema::Ap214,
        header: StepHeader {
            file_name: "pockets.step".into(),
            timestamp: "2026-11-27T00:00:00".into(),
            system: "Signex test".into(),
        },
        product: "pockets".into(),
        include_vias: true,
    })
    .expect("STEP");
    let text = String::from_utf8(step.bytes).expect("ASCII");
    assert_eq!(text.matches("MANIFOLD_SOLID_BREP").count(), 1, "one solid");
    // The holes are the through cutout (0), then the two pockets.
    for floor in ["Pocket 1 floor", "Pocket 2 floor"] {
        assert!(text.contains(floor), "{floor}");
    }
    assert!(
        !text.contains("Pocket 0 floor"),
        "the through cutout has none"
    );
}

/// The test board with a top pocket 0.6 mm deep at (20..26, 20..26) and
/// an unplated 1 mm mounting hole at its middle, drilled through its floor.
fn hole_in_pocket() -> PcbBoard {
    let mut board = board();
    board.sketch = Some(BoardSketch {
        cutouts: vec![PcbCutout {
            uuid: Uuid::from_u128(93),
            boundary: vec![
                Point::new(20.0, 20.0),
                Point::new(26.0, 20.0),
                Point::new(26.0, 26.0),
                Point::new(20.0, 26.0),
            ],
            edge_radius: 0.0,
            through: false,
            depth: Some(0.6),
            side: PocketSide::Top,
        }],
        holes: vec![PcbHole {
            uuid: Uuid::from_u128(94),
            position: Point::new(23.0, 23.0),
            drill: 1.0,
            plated: false,
            net: None,
            unknown_columns: Default::default(),
        }],
        ..BoardSketch::default()
    });
    board
}

#[test]
fn a_hole_in_a_pocket_floor_is_drilled_through_the_floor_not_dropped() {
    let scene = scene_of(&hole_in_pocket());
    assert_eq!(scene.dropped_holes, 0, "the hole in the pocket is kept");
    assert_eq!(scene.pockets_left_out, 0);
    let hit = |at: [f32; 2]| {
        scene
            .scene
            .ray_hit(scene.board.clone(), [at[0], at[1], 10.0], DOWN)
    };
    // Beside the hole: the pocket's floor.
    let floor = hit([21.0, -21.0]);
    assert!(floor.is_some_and(|t| close(t, 10.0 - 1.0)), "{floor:?}");
    // Down the hole's axis: through the floor and the board.
    assert_eq!(hit([23.0, -23.0]), None, "the drill runs through the floor");
}

#[test]
fn a_pocket_at_or_past_the_board_thickness_is_counted_not_cut() {
    for depth in [1.6, 2.0] {
        let mut board = pocketed();
        if let Some(sketch) = board.sketch.as_mut() {
            sketch.cutouts[1].depth = Some(depth);
        }
        let scene = scene_of(&board);
        assert_eq!(scene.pockets_left_out, 1, "{depth}");
        let t = scene
            .scene
            .ray_hit(scene.board.clone(), [16.0, -22.0, 10.0], DOWN);
        assert!(t.is_some_and(|t| close(t, 10.0 - 1.6)), "{depth}: {t:?}");
    }
}

#[test]
fn a_pocket_with_no_depth_is_counted_in_3d_and_in_the_step_model() {
    let mut board = pocketed();
    if let Some(sketch) = board.sketch.as_mut() {
        sketch.cutouts[1].depth = None;
    }
    assert_eq!(scene_of(&board).pockets_left_out, 1);
    let step = step_of(&board);
    assert_eq!(step.pockets_left_out, 1);
}

#[test]
fn the_step_board_drills_a_hole_through_a_pocket_floor() {
    let board = hole_in_pocket();
    let step = step_of(&board);
    assert_eq!(step.dropped_holes, 0);
    assert_eq!(step.pockets_left_out, 0);
    let text = String::from_utf8(step.bytes).expect("ASCII");
    assert_eq!(text.matches("MANIFOLD_SOLID_BREP").count(), 1, "one solid");
    // The pocket is hole 0, the mounting hole 1, the via 2.
    assert!(text.contains("Pocket 0 floor"), "the pocket is cut");
    assert!(text.contains("Hole 1 wall"), "the hole is drilled");
}

/// `pocketed` with its bottom pocket moved to `(x..x + 4, y..y + 4)`.
fn bottom_pocket_at(x: f64, y: f64) -> PcbBoard {
    let mut board = pocketed();
    if let Some(sketch) = board.sketch.as_mut() {
        sketch.cutouts[2].boundary = vec![
            Point::new(x, y),
            Point::new(x + 4.0, y),
            Point::new(x + 4.0, y + 4.0),
            Point::new(x, y + 4.0),
        ];
    }
    board
}

#[test]
fn a_pocket_crossing_the_outline_is_counted_as_a_pocket_in_3d_and_step() {
    // An edge rebate: the bottom pocket runs past x = 50.
    let board = bottom_pocket_at(48.0, 10.0);
    let scene = scene_of(&board);
    assert_eq!(scene.pockets_left_out, 1);
    assert_eq!(scene.dropped_holes, 0, "a pocket is not a hole");
    let step = step_of(&board);
    assert_eq!(step.pockets_left_out, 1);
    assert_eq!(step.dropped_holes, 0, "a pocket is not a hole");
}

/// #3320: a through cutout that crosses the outline is left out and
/// counted as a hole left out, in 3D and in the STEP model; before, it was
/// left out without a count.
#[test]
fn a_through_cutout_crossing_the_outline_is_counted_in_3d_and_step() {
    let mut board = pocketed();
    if let Some(sketch) = board.sketch.as_mut() {
        // Runs past x = 0 at (-2..2, 20..24).
        sketch.cutouts[0].boundary = vec![
            Point::new(-2.0, 20.0),
            Point::new(2.0, 20.0),
            Point::new(2.0, 24.0),
            Point::new(-2.0, 24.0),
        ];
    }
    let scene = scene_of(&board);
    assert_eq!(scene.dropped_holes, 1);
    assert_eq!(scene.pockets_left_out, 0, "a cutout is not a pocket");
    let step = step_of(&board);
    assert_eq!(step.dropped_holes, 1);
    assert_eq!(step.pockets_left_out, 0, "a cutout is not a pocket");
    // The two pockets are still cut.
    let text = String::from_utf8(step.bytes).expect("ASCII");
    for floor in ["Pocket 0 floor", "Pocket 1 floor"] {
        assert!(text.contains(floor), "{floor}");
    }
}

#[test]
fn a_bottom_pocket_under_a_top_pocket_is_counted_as_a_pocket_not_a_hole() {
    // Stacked under the top pocket at (14..18, 20..24).
    let board = bottom_pocket_at(14.0, 20.0);
    let scene = scene_of(&board);
    assert_eq!(scene.pockets_left_out, 1);
    assert_eq!(scene.dropped_holes, 0, "a pocket is not a hole");
    let step = step_of(&board);
    assert_eq!(step.pockets_left_out, 1);
    assert_eq!(step.dropped_holes, 0, "a pocket is not a hole");
}

fn step_of(board: &PcbBoard) -> BoardStep {
    step_with_vias(board, true)
}

/// The STEP model of `board`, its via drills cut when `include_vias`.
fn step_with_vias(board: &PcbBoard, include_vias: bool) -> BoardStep {
    board_step(&BoardStepInput {
        board,
        models: &HashMap::new(),
        schema: StepSchema::Ap214,
        header: StepHeader {
            file_name: "pockets.step".into(),
            timestamp: "2026-11-27T00:00:00".into(),
            system: "Signex test".into(),
        },
        product: "pockets".into(),
        include_vias,
    })
    .expect("STEP")
}

/// #2498: with the vias left out, the via drill is not cut and the other
/// holes keep their place in the hole list.
#[test]
fn the_step_board_leaves_the_vias_out_when_asked() {
    let board = hole_in_pocket();
    let with = String::from_utf8(step_with_vias(&board, true).bytes).expect("ASCII");
    assert!(with.contains("Hole 2 wall"), "the via is drilled");
    let without = step_with_vias(&board, false);
    let text = String::from_utf8(without.bytes).expect("ASCII");
    assert!(!text.contains("Hole 2 wall"), "the via is left out");
    assert!(text.contains("Hole 1 wall"), "the mounting hole stays");
    assert!(text.contains("Pocket 0 floor"), "the pocket stays");
    assert_eq!(without.dropped_holes, 0);
}
