//! Release timings for #3499 and #2906 on a large four-layer board: the
//! live ring restore and the dimension refit every edit runs, and the
//! Remove Unused Pad Shapes preview one dialog option click recomputes;
//! for #3611, the circle pick one Radial or Diameter hover runs and the
//! refit of dimensions on a moved part's pads, with many pad dimensions and
//! dangling ones on the board. Measurements only: each
//! prints min, median and max in ms and a verdict against its budget (the
//! 16 ms frame; 2 ms for a hover pick), and asserts nothing about time. Run
//! with `cargo test --release -p signex-engine perf_ -- --ignored
//! --nocapture`.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use serde_json::json;
use signex_types::corner::CornerRule;
use signex_types::object_id::UuidV7Ids;
use signex_types::pcb::{PcbBoard, Point, Segment, Via};
use signex_types::pcb_dimension::BoardDimension;
use signex_types::pcb_dimension_kind::{DimensionKind, MeasuredCircle};
use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};
use uuid::Uuid;

use super::board_tools::{
    PadShapeCount, PadShapeScope, remove_unused_pad_shapes, restore_pad_shapes,
    unused_pad_shapes_preview,
};
use super::dimension_refit::{circle_by_id, circle_near};
use super::draw::{
    RADIAL_PICK_REACH_MM, new_angular_dimension, new_arc, new_circle_dimension, new_kind_dimension,
    new_listed_dimension, place_item,
};
use super::item_move::move_items;
use super::placement::move_vias;
use super::{BoardCommand, BoardEngine, BoardItem, BoardItemId};

const WARMUPS: usize = 3;
const RUNS: usize = 20;
const BUDGET_MS: f64 = 16.0;
/// A hover's circle pick (#3611): a small part of a frame.
const HOVER_BUDGET_MS: f64 = 2.0;

/// 50 x 30 vias on a 4 mm grid: 1 500.
const COLUMNS: u128 = 50;
const VIAS: u128 = 1_500;
/// 150 parts of two through-hole pads: 300 pads.
const PARTS: u128 = 150;
const GND: u32 = 1;
/// GND and 39 signal nets.
const NETS: u32 = 40;

const VIA: u128 = 0x1_0000;
const OUTER: u128 = 0x2_0000;
const INNER_1: u128 = 0x3_0000;
const INNER_2: u128 = 0x4_0000;
const PROBE: u128 = 0x5_0000;
const PART: u128 = 0x6_0000;
const PAD: u128 = 0x7_0000;
const ARC: u128 = 0x8_0000;
const DIMENSION: u128 = 0x9_0000;

/// The GND via the edits work at (column 3, row 15), whose rings are off
/// both inner layers.
const GND_VIA: u128 = 753;
/// The via a leader and a baseline measure (column 12, row 7).
const MEASURED_VIA: u128 = 2 + 36 * 10;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn overlay() -> PcbLayer {
    PcbLayer::Technical(TechnicalLayer::SilkscreenTop)
}

fn via_at(k: u128) -> Point {
    let (column, row) = ((k % COLUMNS) as f64, (k / COLUMNS) as f64);
    p(4.0 * column, 4.0 * row)
}

/// GND on every third via, the 39 signal nets in turn on the others.
fn via_net(k: u128) -> u32 {
    if k.is_multiple_of(3) {
        GND
    } else {
        2 + (k % u128::from(NETS - 1)) as u32
    }
}

fn track(template: &Segment, n: u128, a: Point, b: Point, layer: &str, net: u32) -> Segment {
    Segment {
        uuid: id(n),
        start: a,
        end: b,
        layer: layer.into(),
        net,
        ..template.clone()
    }
}

fn net_name(net: u32) -> String {
    if net == GND {
        "GND".into()
    } else {
        format!("N{net}")
    }
}

/// Four copper layers and 40 nets, no copper yet.
fn shell() -> PcbBoard {
    let layer = |id: u8, name: &str| json!({"id": id, "name": name, "layer_type": "signal"});
    let nets: Vec<_> = (1..=NETS)
        .map(|n| json!({"number": n, "name": net_name(n)}))
        .collect();
    serde_json::from_value(json!({
        "uuid": id(1),
        "layers": [layer(0, "TopCopper"), layer(1, "Inner1Copper"), layer(2, "Inner2Copper"),
                   layer(31, "BottomCopper")],
        "nets": nets,
    }))
    .expect("a board")
}

/// 1 500 through vias, each with an outer stub along +x (top on even
/// rows, bottom on odd); every third via from the second has a stub up +y
/// on Inner 1, every third from the third one on Inner 1 and Inner 2.
/// 3 000 tracks, and a GND probe track on Inner 1 1 mm above [`GND_VIA`].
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
    for k in 0..VIAS {
        let (at, net) = (via_at(k), via_net(k));
        board.vias.push(Via {
            uuid: id(VIA + k),
            position: at,
            net,
            ..via.clone()
        });
        let outer = if (k / COLUMNS).is_multiple_of(2) {
            "TopCopper"
        } else {
            "BottomCopper"
        };
        let side = p(at.x + 1.5, at.y);
        let up = p(at.x, at.y + 1.5);
        let segments = &mut board.segments;
        segments.push(track(&template, OUTER + k, at, side, outer, net));
        if k % 3 >= 1 {
            segments.push(track(&template, INNER_1 + k, at, up, "Inner1Copper", net));
        }
        if k % 3 == 2 {
            segments.push(track(&template, INNER_2 + k, at, up, "Inner2Copper", net));
        }
    }
    let gnd = via_at(GND_VIA);
    let (a, b) = (p(gnd.x, gnd.y + 1.0), p(gnd.x, gnd.y + 2.0));
    board
        .segments
        .push(track(&template, PROBE, a, b, "Inner1Copper", GND));
}

/// 150 parts below the vias, each with a GND pad and a signal pad.
fn add_parts(board: &mut PcbBoard) {
    let pad = |n: u128, number: &str, x: f64, net: u32| {
        json!({"uuid": id(n), "number": number, "pad_type": "thru",
               "shape": "circle", "position": {"x": x, "y": 0.0}, "size": {"x": 1.6, "y": 1.6},
               "drill": {"diameter": 0.8}, "layers": ["TopCopper", "BottomCopper"],
               "net": {"number": net, "name": net_name(net)}})
    };
    for i in 0..PARTS {
        let at = p(8.0 * (i % 25) as f64, 130.0 + 6.0 * (i / 25) as f64);
        let signal = 2 + (i % u128::from(NETS - 1)) as u32;
        let pads = [
            pad(PAD + 2 * i, "1", 0.0, GND),
            pad(PAD + 2 * i + 1, "2", 2.54, signal),
        ];
        let part = json!({"uuid": id(PART + i), "reference": format!("J{i}"),
                          "position": {"x": at.x, "y": at.y}, "layer": "TopCopper",
                          "pads": pads});
        board
            .footprints
            .push(serde_json::from_value(part).expect("a part"));
    }
}

/// 200 dimensions: 40 aligned between vias, 40 radial and diameter on 40
/// silkscreen arcs, 40 angular on a via's outer and Inner 1 stubs, 40
/// leaders on vias, 20 baselines measuring the first 20 leaders' vias, 20
/// free datum dimensions.
fn add_dimensions(board: &mut PcbBoard) {
    let mut dims: Vec<BoardDimension> = Vec::new();
    let next = |dims: &[BoardDimension]| id(DIMENSION + dims.len() as u128);
    for i in 0..40u128 {
        let at = via_at(36 * i);
        let through = p(at.x + 2.0, at.y - 1.5);
        let aligned = (at, p(at.x + 4.0, at.y), through);
        let d = new_kind_dimension(DimensionKind::Aligned, next(&dims), aligned, overlay());
        dims.push(d.expect("an aligned dimension"));
    }
    for i in 0..40u128 {
        let x = 6.0 * i as f64;
        let points = (p(x, -20.0), p(x + 2.0, -18.0), p(x + 4.0, -20.0));
        let arc = new_arc(board, id(ARC + i), points, overlay(), 0.2).expect("an arc");
        board.free.arcs.push(arc);
        let circle = circle_by_id(board, id(ARC + i)).expect("its circle");
        let kind = if i.is_multiple_of(2) {
            DimensionKind::Radial
        } else {
            DimensionKind::Diameter
        };
        let mut d = BoardDimension::on_circle(kind, next(&dims), &circle, p(x + 3.0, -17.0));
        d.layer = signex_types::format::pcb_layer_token(overlay());
        dims.push(d);
    }
    for i in 0..40u128 {
        let at = via_at(1 + 36 * i);
        let clicks = (
            p(at.x + 1.0, at.y + 0.02),
            p(at.x + 0.02, at.y + 1.0),
            p(at.x + 0.8, at.y + 0.8),
        );
        let d = new_angular_dimension(board, next(&dims), clicks, overlay());
        dims.push(d.expect("two stubs at the via"));
    }
    for i in 0..40u128 {
        let at = via_at(2 + 36 * i);
        let clicks = [at, p(at.x + 0.5, at.y + 1.5), p(at.x + 2.0, at.y + 1.5)];
        let mut d = new_listed_dimension(DimensionKind::Leader, next(&dims), &clicks, overlay())
            .expect("a leader");
        // What `with_leader_object` finds under the tip, set without the
        // board index so the build stays cheap.
        d.measures = Some(id(VIA + 2 + 36 * i));
        dims.push(d);
    }
    for i in 0..40u128 {
        let at = via_at(2 + 36 * i);
        let y = at.y - 1.0;
        let clicks = [
            p(at.x, y),
            p(at.x + 1.0, y),
            p(at.x + 2.0, y),
            p(at.x + 3.0, y),
        ];
        let kind = if i < 20 {
            DimensionKind::Baseline
        } else {
            DimensionKind::Datum
        };
        let mut d = new_listed_dimension(kind, next(&dims), &clicks, overlay()).expect("listed");
        if kind == DimensionKind::Baseline {
            d.measures = Some(id(VIA + 2 + 36 * i));
        }
        dims.push(d);
    }
    board.free.dimensions = dims;
}

/// The large board before Remove Unused Pad Shapes.
fn large_board() -> PcbBoard {
    let mut board = shell();
    add_copper(&mut board);
    add_parts(&mut board);
    add_dimensions(&mut board);
    board
}

fn ring_holders(board: &PcbBoard) -> (usize, usize) {
    let vias = (board.vias.iter()).filter(|v| !v.removed_rings.is_empty());
    let pads =
        (board.footprints.iter().flat_map(|f| &f.pads)).filter(|p| !p.removed_rings.is_empty());
    (vias.count(), pads.count())
}

/// The engine on [`large_board`] after Remove Unused Pad Shapes on every
/// item's inner layers, run as a user runs it.
fn large_engine() -> BoardEngine {
    let mut engine = BoardEngine::new(large_board(), 1);
    let edit = remove_unused_pad_shapes(engine.board(), &PadShapeScope::default(), false)
        .expect("rings to remove");
    engine.execute_batch(edit.commands).expect("removes");
    let board = engine.board();
    let (vias, pads) = ring_holders(board);
    println!(
        "board: {} vias, {} tracks, {} pads, {} arcs, {} dimensions; removed rings on {vias} vias and {pads} pads",
        board.vias.len(),
        board.segments.len(),
        board.footprints.iter().map(|f| f.pads.len()).sum::<usize>(),
        board.free.arcs.len(),
        board.free.dimensions.len(),
    );
    engine
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1_000.0
}

/// Min, median and max of `samples` with the verdict on the median against
/// the frame budget.
fn report(label: &str, samples: &mut [Duration]) {
    report_against(label, samples, BUDGET_MS);
}

/// [`report`] against `budget_ms`.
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

/// Time one user edit (building its commands from the board, then
/// `execute_batch`, so the refit, the live restore and the follow marks
/// all run) `RUNS` times after `WARMUPS`, each undone untimed. `check`
/// reads the board after the first edit, for the log.
fn time_edit(
    engine: &mut BoardEngine,
    label: &str,
    edit: impl Fn(&PcbBoard) -> Vec<BoardCommand>,
    check: impl Fn(&PcbBoard) -> String,
) {
    let mut samples = Vec::with_capacity(RUNS);
    for run in 0..WARMUPS + RUNS {
        let start = Instant::now();
        let commands = edit(engine.board());
        engine.execute_batch(commands).expect("the edit applies");
        let took = start.elapsed();
        if run == 0 {
            println!("{label}: {}", check(engine.board()));
        }
        engine.undo().expect("undoes");
        if run >= WARMUPS {
            samples.push(took);
        }
    }
    report(label, &mut samples);
}

fn move_track(board: &PcbBoard, n: u128, by: Point) -> Vec<BoardCommand> {
    let ids = BTreeSet::from([BoardItemId::Segment(id(n))]);
    move_items(board, &ids, by).expect("the track moves")
}

fn via_rings(board: &PcbBoard, k: u128) -> Vec<String> {
    let via = board.vias.iter().find(|v| v.uuid == id(VIA + k));
    via.expect("the via").removed_rings.clone()
}

/// (a) The outer stub of a GND via nudged along the via: it touches
/// nothing new, but GND's copper changed, so the restore reads the net.
#[test]
#[ignore = "timing: run in release"]
fn perf_live_restore_gnd_track_move_touching_nothing_large_board() {
    let mut engine = large_engine();
    time_edit(
        &mut engine,
        "(a) GND track move, nothing new touched",
        |board| move_track(board, OUTER + GND_VIA, p(0.05, 0.0)),
        |board| format!("GND via rings still off: {:?}", via_rings(board, GND_VIA)),
    );
}

/// (b) The GND probe on Inner 1 moved onto [`GND_VIA`], whose Inner 1 ring
/// is off: the restore puts it back in the same step.
#[test]
#[ignore = "timing: run in release"]
fn perf_live_restore_track_move_large_board() {
    let mut engine = large_engine();
    time_edit(
        &mut engine,
        "(b) track move onto a removed ring",
        |board| move_track(board, PROBE, p(0.0, -1.0)),
        |board| {
            let rings = via_rings(board, GND_VIA);
            let fired = !rings.iter().any(|r| r == "Inner1Copper");
            format!("restore fired: {fired}, rings now off: {rings:?}")
        },
    );
}

/// (c) A via a leader and a baseline measure, dragged with its tracks:
/// both dimensions follow it in the same step.
#[test]
#[ignore = "timing: run in release"]
fn perf_dimension_follow_via_move_large_board() {
    let mut engine = large_engine();
    let leader = id(DIMENSION + 120 + 10);
    let baseline = id(DIMENSION + 160 + 10);
    let before: Vec<Point> = (engine.board().free.dimensions.iter())
        .filter(|d| d.uuid == leader || d.uuid == baseline)
        .map(|d| d.start)
        .collect();
    time_edit(
        &mut engine,
        "(c) via move followed by a leader and a baseline",
        |board| {
            let ids = BTreeSet::from([id(VIA + MEASURED_VIA)]);
            let corner = pcb_geom::stretch_rule(CornerRule::default());
            move_vias(board, &ids, p(0.2, 0.0), corner, &mut UuidV7Ids).expect("the via moves")
        },
        |board| {
            let after: Vec<Point> = (board.free.dimensions.iter())
                .filter(|d| d.uuid == leader || d.uuid == baseline)
                .map(|d| d.start)
                .collect();
            format!("dimension starts {before:?} -> {after:?}")
        },
    );
}

/// Time `preview` `RUNS` times after `WARMUPS`.
fn time_preview(label: &str, preview: impl Fn() -> usize) {
    let mut samples = Vec::with_capacity(RUNS);
    for run in 0..WARMUPS + RUNS {
        let start = Instant::now();
        let rings = preview();
        let took = start.elapsed();
        if run == 0 {
            println!("{label}: {rings} rings counted");
        }
        if run >= WARMUPS {
            samples.push(took);
        }
    }
    report(label, &mut samples);
}

fn total(counts: &[PadShapeCount]) -> usize {
    counts.iter().map(|c| c.vias + c.pads).sum()
}

/// The Remove Unused Pad Shapes preview one dialog option click remakes
/// (`repreview_pad_shapes` calls it through the dialog's `counts`): the
/// whole board with the default options and with the outer layers, a
/// 50-via selection, and Restore's preview after the removal.
#[test]
#[ignore = "timing: run in release"]
fn perf_unused_pad_shapes_preview_large_board() {
    let board = large_board();
    let whole = PadShapeScope::default();
    time_preview("preview: whole board, inner layers", || {
        total(&unused_pad_shapes_preview(&board, &whole, false))
    });
    time_preview("preview: whole board, outer layers too", || {
        total(&unused_pad_shapes_preview(&board, &whole, true))
    });
    let selection = PadShapeScope {
        ids: Some((0..50u128).map(|i| id(VIA + 30 * i)).collect()),
        ..PadShapeScope::default()
    };
    time_preview("preview: 50 selected vias", || {
        total(&unused_pad_shapes_preview(&board, &selection, false))
    });
    let engine = large_engine();
    time_preview("restore preview: whole board", || {
        restore_pad_shapes(engine.board(), &whole, None)
            .map(|edit| total(&edit.report.pad_shapes))
            .unwrap_or_default()
    });
}

/// Where the first part's GND pad (J0, pad 1, 1.6 mm, drill 0.8) sits: a
/// click 0.1 mm off its rim, and one 0.05 mm off its drill edge.
const RIM_CLICK: (f64, f64) = (0.9, 130.0);
const HOLE_CLICK: (f64, f64) = (0.45, 130.0);

/// (d) One Radial or Diameter hover near a pad (#3611): `circle_near` over
/// the whole board, every free arc, drawing, pad rim and drill hole.
#[test]
#[ignore = "timing: run in release"]
fn perf_circle_pick_hover_near_a_pad_large_board() {
    let engine = large_engine();
    let board = engine.board();
    let at = p(RIM_CLICK.0, RIM_CLICK.1);
    let mut samples = Vec::with_capacity(RUNS);
    for run in 0..WARMUPS + RUNS {
        let start = Instant::now();
        let circle = circle_near(board, at, RADIAL_PICK_REACH_MM);
        let took = start.elapsed();
        if run == 0 {
            let picked = circle.map(|c| (c.uuid == id(PAD), c.radius));
            println!("(d) hover pick: (the pad's rim, radius) {picked:?}");
        }
        if run >= WARMUPS {
            samples.push(took);
        }
    }
    report_against(
        "(d) circle pick, one hover near a pad",
        &mut samples,
        HOVER_BUDGET_MS,
    );
}

/// (e) The part J0, whose GND pad a diameter (its rim) and a radial (its
/// drill) measure, moved: both follow it in the same step.
#[test]
#[ignore = "timing: run in release"]
fn perf_dimension_refit_part_move_large_board() {
    let mut engine = large_engine();
    let dimensions = [
        (DimensionKind::Diameter, RIM_CLICK, DIMENSION + 200),
        (DimensionKind::Radial, HOLE_CLICK, DIMENSION + 201),
    ];
    for (kind, (x, y), n) in dimensions {
        let d = new_circle_dimension(kind, engine.board(), id(n), p(x, y), overlay())
            .expect("a circle under the click");
        engine
            .execute(place_item(BoardItem::Dimension(d)))
            .expect("placed");
    }
    let starts = |board: &PcbBoard| -> Vec<Point> {
        (board.free.dimensions.iter())
            .filter(|d| d.uuid == id(DIMENSION + 200) || d.uuid == id(DIMENSION + 201))
            .map(|d| d.start)
            .collect()
    };
    let before = starts(engine.board());
    time_edit(
        &mut engine,
        "(e) part move followed by a diameter and a radial on its pad",
        |_| {
            vec![BoardCommand::MoveFootprint {
                footprint: id(PART),
                to: p(1.0, 131.0),
            }]
        },
        |board| format!("dimension starts {before:?} -> {:?}", starts(board)),
    );
}

/// The dimensions (f) adds on pads: a diameter on the rim and a radial on
/// the drill of the GND pad of J0..J49.
const PAD_DIMENSION: u128 = DIMENSION + 0x1000;
/// The radials (f) adds on circles no longer on the board.
const DANGLING: u128 = DIMENSION + 0x2000;

/// (f) The part J0 moved on a board where 100 dimensions measure pads (the
/// rim and the drill of 50 parts' GND pads) and 50 more name circles a swap
/// or an ECO took off the board: the refit resolves them all from one id
/// lookup, not a scan of every pad per dimension.
#[test]
#[ignore = "timing: run in release"]
fn perf_dimension_refit_many_pad_dimensions_part_move_large_board() {
    let mut engine = large_engine();
    let mut placed = Vec::new();
    for i in 0..50u128 {
        let pad = p(8.0 * (i % 25) as f64, 130.0 + 6.0 * (i / 25) as f64);
        let clicks = [
            (DimensionKind::Diameter, 0.9),
            (DimensionKind::Radial, 0.45),
        ];
        for (k, (kind, off)) in (0u128..).zip(clicks) {
            let at = p(pad.x + off, pad.y);
            let n = PAD_DIMENSION + 2 * i + k;
            let d = new_circle_dimension(kind, engine.board(), id(n), at, overlay())
                .expect("a circle under the click");
            placed.push(place_item(BoardItem::Dimension(d)));
        }
    }
    for i in 0..50u128 {
        let gone = MeasuredCircle {
            uuid: id(0xdead_0000 + i),
            centre: p(-10.0 - 3.0 * i as f64, -40.0),
            radius: 0.5,
        };
        let at = p(gone.centre.x + 1.0, gone.centre.y);
        let mut d = BoardDimension::on_circle(DimensionKind::Radial, id(DANGLING + i), &gone, at);
        d.layer = signex_types::format::pcb_layer_token(overlay());
        placed.push(place_item(BoardItem::Dimension(d)));
    }
    engine.execute_batch(placed).expect("placed");
    let on_j0 = |board: &PcbBoard| -> Vec<Point> {
        (board.free.dimensions.iter())
            .filter(|d| d.uuid == id(PAD_DIMENSION) || d.uuid == id(PAD_DIMENSION + 1))
            .map(|d| d.start)
            .collect()
    };
    let before = on_j0(engine.board());
    time_edit(
        &mut engine,
        "(f) part move with 100 pad dimensions and 50 dangling ones on the board",
        |_| {
            vec![BoardCommand::MoveFootprint {
                footprint: id(PART),
                to: p(1.0, 131.0),
            }]
        },
        |board| format!("J0's dimension starts {before:?} -> {:?}", on_j0(board)),
    );
}
