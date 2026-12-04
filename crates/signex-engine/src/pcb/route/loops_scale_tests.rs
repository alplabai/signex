//! Loop removal on a big net (#3498, review 2026-12-04): a ground net of
//! 5 000 stitching vias under a pour, with an old run elsewhere on it that
//! a landing route duplicates. The work stays near linear in the net's
//! copper (an always-on guard on the pairs tested), only the route nets'
//! pours are ever filled, and the timing in a release build is checked by
//! the ignored test.

use serde_json::json;
use signex_types::pcb::{PcbBoard, Point, Via};
use uuid::Uuid;

use super::tests::{A, B, board, pad, track};
use super::*;
use crate::pcb::draw::new_via;
use crate::pcb::items::BoardItemId;

const VIAS: u128 = 5_000;

/// Pads 1 (0, 0) and 2 (10, 0) of net A joined by the old run up, across
/// and down; 5 000 net A vias on a 2 mm grid from (20, 20), under a net A
/// pour; a net B pour off to the side.
fn big_net_board() -> PcbBoard {
    let mut board = board(
        vec![
            pad(1, 0.0, 0.0, A),
            pad(2, 10.0, 0.0, A),
            pad(3, 0.0, -20.0, B),
        ],
        vec![
            track(11, (0.0, 0.0), (0.0, 5.0), 1),
            track(12, (0.0, 5.0), (10.0, 5.0), 1),
            track(13, (10.0, 5.0), (10.0, 0.0), 1),
        ],
    );
    let template = Via {
        net: 1,
        ..new_via(&board, Uuid::from_u128(1), Point::new(0.0, 0.0))
    };
    for k in 0..VIAS {
        let (col, row) = ((k % 100) as f64, (k / 100) as f64);
        board.vias.push(Via {
            uuid: Uuid::from_u128(0x10_000 + k),
            position: Point::new(20.0 + 2.0 * col, 20.0 + 2.0 * row),
            ..template.clone()
        });
    }
    let pour = |uuid: u128, net: u32, (x0, y0, x1, y1): (f64, f64, f64, f64)| {
        serde_json::from_value::<signex_types::pcb::Zone>(json!({
            "uuid": Uuid::from_u128(uuid), "net": net, "layer": "TopCopper",
            "fill_type": "pour",
            "outline": [{"x": x0, "y": y0}, {"x": x1, "y": y0}, {"x": x1, "y": y1},
                        {"x": x0, "y": y1}],
        }))
        .unwrap()
    };
    board.zones.push(pour(40, 1, (18.0, 18.0, 220.0, 120.0)));
    board.zones.push(pour(41, 2, (-5.0, -30.0, 5.0, -10.0)));
    board
}

fn straight() -> RouteDraft {
    RouteDraft {
        tracks: vec![serde_json::from_value(track(100, (0.0, 0.0), (10.0, 0.0), 1)).unwrap()],
        ..RouteDraft::default()
    }
}

fn on() -> LoopRemoval {
    LoopRemoval {
        remove: true,
        with_vias: false,
        net_antennas: true,
    }
}

/// Only the old run goes; the build tests a few pairs per item, not all
/// pairs; no pour is filled, since the items' own contacts already show
/// nothing splits (net B's never is).
#[test]
fn a_5000_via_net_removes_only_the_old_run_with_near_linear_work() {
    let board = big_net_board();
    let (removed, work) = loop_removal_counted(&board, &straight(), &[1], on());
    let expected: Vec<BoardItemId> = [11, 12, 13]
        .map(|n| BoardItemId::Segment(Uuid::from_u128(n)))
        .to_vec();
    assert_eq!(removed, expected);
    assert!(work.nodes as u128 > VIAS, "{work:?}");
    assert!(work.pair_tests <= 64 * work.nodes, "{work:?}");
    assert_eq!(work.pours_filled, 0, "{work:?}");
}

/// Run with `cargo test --release -p signex-engine -- --ignored
/// loop_removal_on_a_5000_via_net`: the check a landing route runs on the
/// UI thread stays within 50 ms on a 5 000 via net.
#[test]
#[ignore = "timing: run in release"]
fn loop_removal_on_a_5000_via_net_lands_within_budget() {
    let board = big_net_board();
    let draft = straight();
    let start = std::time::Instant::now();
    let removed = loop_removal(&board, &draft, &[1], on());
    let took = start.elapsed();
    assert_eq!(removed.len(), 3);
    assert!(took.as_millis() < 50, "{took:?}");
}
