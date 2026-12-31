//! #4267: how long the Gerber writer takes on one large hatched pour, the
//! case where the writer's region normalising cost the most. Not a budget
//! test: it prints the times so two builds can be compared. Run in release:
//!
//! `cargo test -p signex-output --release --test gerber_hatch_timing -- --ignored --nocapture`

use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::json;
use signex_output::fab::{FabExtras, FabOptions, generate};
use signex_types::format::SnxPcb;
use signex_types::pcb::{NetDef, PcbBoard, Point, Zone};
use signex_types::zone_pour::POUR_FILL;
use signex_types::zone_pour_shape::PourFillMode;

/// Gerber runs timed; the median is printed.
const RUNS: usize = 10;

/// A board of the corpus's layers holding only a 200 mm square GND pour,
/// hatched with 0.25 mm lines and 0.25 mm gaps, inside a 220 mm outline.
fn hatched_pour_board() -> PcbBoard {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../signex-types/tests/corpus/pcb/routed_board.snxpcb");
    let text = std::fs::read_to_string(path).expect("corpus file");
    let mut board = SnxPcb::parse(&text).expect("corpus parses").board;
    board.footprints.clear();
    board.segments.clear();
    board.vias.clear();
    board.outline = [(0.0, 0.0), (220.0, 0.0), (220.0, 220.0), (0.0, 220.0)]
        .map(|(x, y)| Point::new(x, y))
        .to_vec();
    board.nets = vec![NetDef {
        number: 1,
        name: "GND".into(),
    }];
    let corners = [(10.0, 10.0), (210.0, 10.0), (210.0, 210.0), (10.0, 210.0)];
    let outline: Vec<_> = (corners.iter())
        .map(|&(x, y)| json!({"x": x, "y": y}))
        .collect();
    let mut pour: Zone = serde_json::from_value(json!({
        "uuid": uuid::Uuid::from_u128(0x4267), "net": 1, "net_name": "GND",
        "layer": "TopCopper", "fill_type": POUR_FILL, "outline": outline,
    }))
    .expect("a pour");
    pour.fill_mode = PourFillMode::Hatched;
    pour.hatch_width = 0.25;
    pour.hatch_gap = 0.25;
    board.zones = vec![pour];
    board
}

#[test]
#[ignore = "a timing run: release build, --ignored --nocapture"]
fn time_the_gerber_of_a_large_hatched_pour() {
    let board = hatched_pour_board();
    let started = Instant::now();
    let extras = FabExtras::of_board(&board);
    let fill = started.elapsed();
    let holes: usize = extras.zone_fills.iter().map(|r| r.holes.len()).sum();
    let options = FabOptions {
        drill: false,
        centroid: false,
        test_netlist: false,
        ipc2581: false,
        odb: None,
        ..FabOptions::all("fab")
    };
    let mut bytes = 0;
    let mut times: Vec<Duration> = (0..RUNS)
        .map(|_| {
            let started = Instant::now();
            let set = generate(&board, &extras, &options).expect("generates");
            let took = started.elapsed();
            bytes = set.files.iter().map(|f| f.contents.len()).sum::<usize>();
            took
        })
        .collect();
    times.sort_unstable();
    println!(
        "hatched pour: {} regions, {holes} holes; fill {:.1} ms; \
         Gerber median of {RUNS} {:.1} ms (min {:.1}, max {:.1}); {bytes} bytes",
        extras.zone_fills.len(),
        fill.as_secs_f64() * 1e3,
        times[RUNS / 2].as_secs_f64() * 1e3,
        times[0].as_secs_f64() * 1e3,
        times[RUNS - 1].as_secs_f64() * 1e3,
    );
    assert!(holes > 100_000, "the pour is hatched: {holes} holes");
}
