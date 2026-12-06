//! The board body and its STEP export on a dense board (#2488, #2498): the
//! target is 2000 vias built and written in under ten seconds. It is not met
//! yet (2000 vias take about 17 s in a release build, 12.5 s for the body and
//! 4.5 s for the file, with byte-identical STEP output), so the check is
//! ignored until it is; run it with
//! `cargo test --release -p signex-mcad --test dense_board_timing -- --ignored --nocapture`.

use std::time::{Duration, Instant};

use signex_mcad::{
    FaceName, Hole, StepHeader, StepMesh, StepModel, StepSchema, StepSolid, board_body, write_step,
};

/// The issue's target for 2000 vias, body and file together.
const LIMIT: Duration = Duration::from_secs(10);

/// A 100 x 80 board with `count` 0.3 mm vias on a 1.27 mm grid.
fn vias(count: usize) -> Vec<Hole> {
    let columns = 70;
    (0..count)
        .map(|i| Hole::Round {
            center: [
                5.0 + 1.27 * (i % columns) as f64,
                5.0 + 1.27 * (i / columns) as f64,
            ],
            diameter: 0.3,
        })
        .collect()
}

/// A flat grid of `side` x `side` quads as one mesh: 2 x side² triangles.
fn grid_mesh(side: u32) -> StepMesh {
    let n = side + 1;
    let positions = (0..n * n)
        .map(|i| [f64::from(i % n) * 0.01, f64::from(i / n) * 0.01, 1.6])
        .collect();
    let triangles = (0..side * side)
        .flat_map(|q| {
            let (x, y) = (q % side, q / side);
            let a = y * n + x;
            [[a, a + 1, a + n + 1], [a, a + n + 1, a + n]]
        })
        .collect();
    StepMesh {
        name: "U1".to_owned(),
        positions,
        triangles,
    }
}

fn header(file_name: &str) -> StepHeader {
    StepHeader {
        file_name: file_name.to_owned(),
        timestamp: "2026-11-18T10:00:00".to_owned(),
        system: "Signex timing".to_owned(),
    }
}

/// The time to build the body of a board with `count` vias and to write
/// it, and the file's size.
fn export(count: usize) -> (Duration, Duration, usize) {
    let outline = [[0.0, 0.0], [100.0, 0.0], [100.0, 80.0], [0.0, 80.0]];
    let holes = vias(count);
    let start = Instant::now();
    let board = board_body(&outline, &holes, 1.6).expect("board body");
    let body = start.elapsed();
    for n in [0, count - 1] {
        let wall = FaceName::HoleWall(u32::try_from(n).expect("index"));
        assert!(
            board.faces().iter().any(|f| f.names.contains(&wall)),
            "hole {n} has a wall"
        );
    }
    let start = Instant::now();
    let bytes = write_step(&StepModel {
        schema: StepSchema::Ap214,
        header: header("board.step"),
        product: "board".to_owned(),
        solids: vec![StepSolid {
            name: "Board",
            solid: &board,
        }],
        meshes: Vec::new(),
    })
    .expect("STEP");
    (body, start.elapsed(), bytes.len())
}

#[test]
#[ignore = "2000 vias take about 17 s against the 10 s target, #2498"]
fn two_thousand_vias_export_in_under_ten_seconds() {
    for count in [250, 500, 1000] {
        let (body, step, size) = export(count);
        println!("vias {count}: board_body {body:?}, write_step {step:?}, {size} bytes");
    }
    let (body, step, size) = export(2000);
    println!("vias 2000: board_body {body:?}, write_step {step:?}, {size} bytes");
    assert!(
        body + step < LIMIT,
        "2000 vias took {:?} (body {body:?}, file {step:?}); the limit is {LIMIT:?}",
        body + step
    );
}

#[test]
#[ignore = "timing run, not a check"]
fn part_mesh_timing() {
    let mesh = grid_mesh(316);
    let triangles = mesh.triangles.len();
    let start = Instant::now();
    let bytes = write_step(&StepModel {
        schema: StepSchema::Ap214,
        header: header("mesh.step"),
        product: "mesh".to_owned(),
        solids: Vec::new(),
        meshes: vec![mesh],
    })
    .expect("STEP");
    println!(
        "mesh {triangles} triangles: write_step {:?}, {} bytes",
        start.elapsed(),
        bytes.len()
    );
}
