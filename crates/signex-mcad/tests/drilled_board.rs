//! Round holes drilled in the extruded profile (#2498), side by side with
//! holes still cut one by one, and the watch that hears a long build and
//! can stop it.

use std::f64::consts::PI;

use signex_mcad::{
    BuildStage, BuildWatch, FaceName, Hole, McadError, Solid, StepHeader, StepModel, StepSchema,
    StepSolid, TessellationTolerance, board_body, board_body_watched, tessellate,
    write_step_watched,
};

const THICKNESS: f64 = 1.6;
const SQUARE: [[f64; 2]; 4] = [[0.0, 0.0], [20.0, 0.0], [20.0, 20.0], [0.0, 20.0]];

fn round(x: f64, y: f64, diameter: f64) -> Hole {
    Hole::Round {
        center: [x, y],
        diameter,
    }
}

/// An 8 x 8 grid of 0.4 mm vias at a 2 mm pitch.
fn via_grid() -> Vec<Hole> {
    (0..64)
        .map(|i| {
            round(
                3.0 + 2.0 * f64::from(i % 8),
                3.0 + 2.0 * f64::from(i / 8),
                0.4,
            )
        })
        .collect()
}

fn count_named(solid: &Solid, name: FaceName) -> usize {
    solid
        .faces()
        .iter()
        .filter(|f| f.names.contains(&name))
        .count()
}

#[test]
fn a_via_grid_has_a_named_wall_per_via_and_the_exact_volume() {
    let holes = via_grid();
    let mut board = board_body(&SQUARE, &holes, THICKNESS).expect("board body");
    assert_eq!(count_named(&board, FaceName::Top), 1, "{:?}", board.faces());
    assert_eq!(count_named(&board, FaceName::Bottom), 1);
    for side in 0..4 {
        assert_eq!(count_named(&board, FaceName::OutlineSide(side)), 1);
    }
    for via in 0..64 {
        assert!(
            count_named(&board, FaceName::HoleWall(via)) >= 1,
            "via {via}: {:?}",
            board.faces()
        );
    }
    assert!(board.faces().iter().all(|f| !f.names.is_empty()));

    let want = (400.0 - 64.0 * PI * 0.2 * 0.2) * THICKNESS;
    let volume = board.volume().expect("volume");
    assert!(
        (volume - want).abs() <= 1e-5 * want,
        "volume {volume}, want {want}"
    );
    let mesh = tessellate(&board, TessellationTolerance::default()).expect("mesh");
    let meshed = mesh.signed_volume();
    assert!(
        (meshed - want).abs() <= 0.01 * want,
        "mesh volume {meshed}, want {want}"
    );
}

/// Two discs of radius `r` whose centres are `d` apart cover this much.
fn two_discs(r: f64, d: f64) -> f64 {
    let lens = 2.0 * r * r * (d / (2.0 * r)).acos() - 0.5 * d * (4.0 * r * r - d * d).sqrt();
    2.0 * PI * r * r - lens
}

#[test]
fn drilled_and_cut_holes_make_one_body() {
    let holes = [
        // Clear of everything: drilled.
        round(10.0, 10.0, 2.0),
        // Inside the triangle's box, clear of the triangle itself: cut.
        round(16.3, 5.3, 0.8),
        // An overlapping pair: cut.
        round(5.0, 5.0, 2.0),
        round(6.0, 5.0, 2.0),
        Hole::Polygon(vec![[14.0, 3.0], [17.0, 3.0], [14.0, 6.0]]),
        // Clear of everything: drilled.
        round(15.0, 15.0, 1.0),
    ];
    let mut board = board_body(&SQUARE, &holes, THICKNESS).expect("board body");
    for hole in [0, 1, 2, 3, 5] {
        assert!(
            count_named(&board, FaceName::HoleWall(hole)) >= 1,
            "hole {hole}: {:?}",
            board.faces()
        );
    }
    assert_eq!(count_named(&board, FaceName::CutoutWall(4)), 3);
    assert_eq!(count_named(&board, FaceName::Top), 1);
    assert_eq!(count_named(&board, FaceName::Bottom), 1);

    let removed = PI + PI * 0.16 + two_discs(1.0, 1.0) + 4.5 + PI * 0.25;
    let want = (400.0 - removed) * THICKNESS;
    let volume = board.volume().expect("volume");
    assert!(
        (volume - want).abs() <= 1e-5 * want,
        "volume {volume}, want {want}"
    );
}

/// Records what it hears; asks to stop once it has heard `stop_after`
/// reports.
#[derive(Default)]
struct Recorder {
    heard: Vec<(BuildStage, usize, usize)>,
    stop_after: Option<usize>,
}

impl BuildWatch for Recorder {
    fn progressed(&mut self, stage: BuildStage, done: usize, total: usize) {
        self.heard.push((stage, done, total));
    }

    fn is_cancelled(&self) -> bool {
        self.stop_after.is_some_and(|n| self.heard.len() >= n)
    }
}

fn sample_holes() -> Vec<Hole> {
    vec![
        round(5.0, 5.0, 1.0),
        round(10.0, 5.0, 1.0),
        Hole::Polygon(vec![[14.0, 3.0], [17.0, 3.0], [17.0, 6.0], [14.0, 6.0]]),
        round(15.0, 15.0, 1.0),
    ]
}

#[test]
fn the_body_build_reports_its_holes_from_none_to_all() {
    let holes = sample_holes();
    let mut watch = Recorder::default();
    board_body_watched(&SQUARE, &holes, THICKNESS, &mut watch).expect("board body");
    let total = holes.len() + 1;
    assert_eq!(watch.heard.first(), Some(&(BuildStage::Body, 0, total)));
    assert_eq!(watch.heard.last(), Some(&(BuildStage::Body, total, total)));
    assert!(
        watch.heard.windows(2).all(|w| w[0].1 <= w[1].1),
        "{:?}",
        watch.heard
    );
}

#[test]
fn a_cancelled_body_build_stops_with_cancelled() {
    let holes = sample_holes();
    for stop_after in [0, 1, 2] {
        let mut watch = Recorder {
            stop_after: Some(stop_after),
            ..Recorder::default()
        };
        let result = board_body_watched(&SQUARE, &holes, THICKNESS, &mut watch);
        assert!(
            matches!(result, Err(McadError::Cancelled { .. })),
            "stop after {stop_after}: {result:?}"
        );
    }
}

/// `count` clear 0.4 mm vias at a 2 mm pitch on a board wide enough.
fn vias(count: u32) -> Vec<Hole> {
    (0..count)
        .map(|i| {
            round(
                2.0 + 2.0 * f64::from(i % 20),
                2.0 + 2.0 * f64::from(i / 20),
                0.4,
            )
        })
        .collect()
}

/// #2498: drilling adds a constant number of faces per via, so the face
/// count grows linearly: doubling the vias doubles the extra faces.
#[test]
fn the_face_count_grows_linearly_with_the_vias() {
    let outline = [[0.0, 0.0], [42.0, 0.0], [42.0, 42.0], [0.0, 42.0]];
    let faces = |count: u32| {
        board_body(&outline, &vias(count), THICKNESS)
            .expect("board body")
            .face_count()
    };
    let (none, small, mid, large) = (faces(0), faces(10), faces(20), faces(40));
    assert!(small > none);
    assert_eq!(mid - small, small - none, "10 -> 20 vias");
    assert_eq!(large - mid, 2 * (mid - small), "20 -> 40 vias");
}

fn model(board: &Solid) -> StepModel<'_> {
    StepModel {
        schema: StepSchema::Ap214,
        header: StepHeader {
            file_name: "board.step".to_owned(),
            timestamp: "2026-11-29T10:00:00".to_owned(),
            system: "Signex test".to_owned(),
        },
        product: "board".to_owned(),
        solids: vec![StepSolid {
            name: "Board",
            solid: board,
        }],
        meshes: Vec::new(),
    }
}

#[test]
fn the_step_writer_reports_its_faces_and_stops_when_asked() {
    let board = board_body(&SQUARE, &sample_holes(), THICKNESS).expect("board body");
    let faces = board.face_count();

    let mut watch = Recorder::default();
    let bytes = write_step_watched(&model(&board), &mut watch).expect("STEP");
    assert!(!bytes.is_empty());
    assert_eq!(
        watch.heard.first(),
        Some(&(BuildStage::StepFaces, 0, faces))
    );
    assert_eq!(
        watch.heard.last(),
        Some(&(BuildStage::StepFaces, faces, faces))
    );

    let mut stopping = Recorder {
        stop_after: Some(2),
        ..Recorder::default()
    };
    let result = write_step_watched(&model(&board), &mut stopping);
    assert!(
        matches!(result, Err(McadError::Cancelled { .. })),
        "{result:?}"
    );
}
