//! Release timings for #3616 on a large poured four-layer board: the design
//! rule check reading every pour's fill, next to the fill alone and the
//! check of the same board without pours, and the checks one DRC fix of a
//! finding runs at most (`fix_style`). Measurements only: each prints
//! min, median and max in ms and a verdict against its budget, and asserts
//! nothing about time. Run with `cargo test --release -p signex-drc --test
//! pour_perf -- --ignored --nocapture`.

use std::time::{Duration, Instant};

use serde_json::json;
use signex_drc::{DrcReport, DrcRules, run};
use signex_types::pcb::{PcbBoard, Point, Segment, Via, Zone};
use uuid::Uuid;

const WARMUPS: usize = 1;
const RUNS: usize = 5;
/// A check runs off the UI thread; a second is what a user waits for on
/// Run DRC of a board this size.
const BUDGET_MS: f64 = 1_000.0;

/// 50 x 30 vias on a 4 mm grid: 1 500, every third on GND.
const COLUMNS: u128 = 50;
const VIAS: u128 = 1_500;
const GND: u32 = 1;
const NETS: u32 = 40;

const VIA: u128 = 0x1_0000;
const OUTER: u128 = 0x2_0000;
const INNER: u128 = 0x3_0000;
const POUR: u128 = 0x4_0000;

const LAYERS: [&str; 4] = ["TopCopper", "Inner1Copper", "Inner2Copper", "BottomCopper"];

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn via_at(k: u128) -> Point {
    let (column, row) = ((k % COLUMNS) as f64, (k / COLUMNS) as f64);
    p(4.0 * column, 4.0 * row)
}

fn via_net(k: u128) -> u32 {
    if k.is_multiple_of(3) {
        GND
    } else {
        2 + (k % u128::from(NETS - 1)) as u32
    }
}

/// Four copper layers, 40 nets and an outline round the via grid.
fn shell() -> PcbBoard {
    let layer = |id: u8, name: &str| json!({"id": id, "name": name, "layer_type": "signal"});
    let nets: Vec<_> = (1..=NETS)
        .map(|n| json!({"number": n, "name": format!("N{n}")}))
        .collect();
    let outline = [(-3.0, -3.0), (199.0, -3.0), (199.0, 119.0), (-3.0, 119.0)]
        .map(|(x, y)| json!({"x": x, "y": y}));
    serde_json::from_value(json!({
        "uuid": id(1),
        "layers": [layer(0, LAYERS[0]), layer(1, LAYERS[1]), layer(2, LAYERS[2]),
                   layer(31, LAYERS[3])],
        "nets": nets,
        "outline": outline,
    }))
    .expect("a board")
}

/// 1 500 through vias, each with a 1.5 mm stub along +x on an outer layer
/// and, for two in three, one up +y on an inner layer: 2 500 tracks.
fn add_copper(board: &mut PcbBoard) {
    let via: Via = serde_json::from_value(json!({
        "uuid": id(0), "position": {"x": 0.0, "y": 0.0}, "diameter": 0.6, "drill": 0.3,
        "layers": ["TopCopper", "BottomCopper"], "net": 0
    }))
    .expect("a via");
    let template: Segment = serde_json::from_value(json!({
        "uuid": id(0), "start": {"x": 0.0, "y": 0.0}, "end": {"x": 1.0, "y": 0.0},
        "width": 0.25, "layer": "TopCopper", "net": 0
    }))
    .expect("a track");
    let track = |n: u128, a: Point, b: Point, layer: &str, net: u32| Segment {
        uuid: id(n),
        start: a,
        end: b,
        layer: layer.into(),
        net,
        ..template.clone()
    };
    for k in 0..VIAS {
        let (at, net) = (via_at(k), via_net(k));
        board.vias.push(Via {
            uuid: id(VIA + k),
            position: at,
            net,
            ..via.clone()
        });
        let outer = LAYERS[if (k / COLUMNS).is_multiple_of(2) {
            0
        } else {
            3
        }];
        let side = p(at.x + 1.5, at.y);
        board.segments.push(track(OUTER + k, at, side, outer, net));
        if k % 3 >= 1 {
            let inner = LAYERS[(k % 3) as usize];
            let up = p(at.x, at.y + 1.5);
            board.segments.push(track(INNER + k, at, up, inner, net));
        }
    }
}

/// A GND pour over the whole board on each copper layer, thermal relief on
/// the outer two, and a net-2 pour of a higher priority over a quarter of
/// Inner 2.
fn add_pours(board: &mut PcbBoard) {
    let pour = |n: u128, net: u32, layer: &str, (x0, y0, x1, y1): (f64, f64, f64, f64)| {
        let outline =
            [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(x, y)| json!({"x": x, "y": y}));
        serde_json::from_value::<Zone>(json!({
            "uuid": id(POUR + n), "net": net, "layer": layer, "fill_type": "pour",
            "clearance": 0.3, "outline": outline,
        }))
        .expect("a pour")
    };
    for (i, layer) in LAYERS.iter().enumerate() {
        let mut gnd = pour(i as u128, GND, layer, (-2.0, -2.0, 198.0, 118.0));
        gnd.thermal_relief = i == 0 || i == 3;
        gnd.thermal_gap = 0.25;
        gnd.thermal_width = 0.3;
        board.zones.push(gnd);
    }
    let mut quarter = pour(10, 2, LAYERS[2], (-2.0, -2.0, 98.0, 58.0));
    quarter.priority = 1;
    board.zones.push(quarter);
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1_000.0
}

fn report_against(label: &str, samples: &mut [Duration], budget_ms: f64) {
    samples.sort();
    let (min, median, max) = (
        ms(samples[0]),
        ms(samples[samples.len() / 2]),
        ms(samples[samples.len() - 1]),
    );
    let verdict = if median < budget_ms { "OK" } else { "OVER" };
    println!(
        "{label}: min {min:.3} ms, median {median:.3} ms, max {max:.3} ms over {} runs; BUDGET {budget_ms}ms: {verdict} (median)",
        samples.len()
    );
}

fn time<T>(label: &str, budget_ms: f64, mut work: impl FnMut() -> T, say: impl Fn(&T) -> String) {
    let mut samples = Vec::with_capacity(RUNS);
    for i in 0..WARMUPS + RUNS {
        let start = Instant::now();
        let out = work();
        let took = start.elapsed();
        if i == 0 {
            println!("{label}: {}", say(&out));
        }
        if i >= WARMUPS {
            samples.push(took);
        }
    }
    report_against(label, &mut samples, budget_ms);
}

fn findings(report: &DrcReport) -> String {
    format!("{} findings", report.violations.len())
}

#[test]
#[ignore = "release timing: cargo test --release -p signex-drc --test pour_perf -- --ignored --nocapture"]
fn perf_drc_on_a_large_poured_board() {
    let mut bare = shell();
    add_copper(&mut bare);
    let mut poured = bare.clone();
    add_pours(&mut poured);
    let rules = DrcRules::new(200_000);
    let fills = pcb_geom::zone_fills(&poured);
    let edges: usize = fills
        .iter()
        .flat_map(|f| &f.pieces)
        .map(|piece| piece.outer.len() + piece.holes.iter().map(Vec::len).sum::<usize>())
        .sum();
    println!(
        "board: {} vias, {} tracks, {} pours, {edges} fill edges",
        poured.vias.len(),
        poured.segments.len(),
        poured.zones.len()
    );
    time(
        "drc without pours",
        BUDGET_MS,
        || run(&bare, &rules),
        findings,
    );
    time(
        "zone fills alone",
        BUDGET_MS,
        || pcb_geom::zone_fills(&poured),
        |f| format!("{} fills", f.iter().count()),
    );
    time(
        "drc with pours",
        BUDGET_MS,
        || run(&poured, &rules),
        findings,
    );
    time(
        "drc_fix-style target without pours",
        FIX_BUDGET_MS,
        || fix_style(&bare, &rules),
        findings,
    );
    time(
        "drc_fix-style target with pours",
        FIX_BUDGET_MS,
        || fix_style(&poured, &rules),
        findings,
    );
}

/// The checks one Fix of one finding runs at most in `signex_engine`'s
/// `drc_fix::fix_findings`: the first run, then one per attempt (its
/// `MAX_ATTEMPTS`, 4), each on a copy with one track moved.
const FIX_RUNS: usize = 5;
/// Five checks of [`BUDGET_MS`] each.
const FIX_BUDGET_MS: f64 = 5.0 * BUDGET_MS;

/// [`FIX_RUNS`] checks of `board`, a track moved 10 µm further before each
/// check after the first; the last report.
fn fix_style(board: &PcbBoard, rules: &DrcRules) -> DrcReport {
    let mut trial = board.clone();
    let first = run(&trial, rules);
    (1..FIX_RUNS).fold(first, |_, _| {
        trial.segments[0].end.x += 0.01;
        run(&trial, rules)
    })
}
