//! Every per-layer copy of an item is paired (#2401, #3499). A via or pad
//! with per-layer sizes is one copper item per size; this was missed
//! before, when the check compared only the first copy of the item it
//! found nearby. Against a single-copy item such as a track the breach
//! was still found from the via's side, so the miss needs two items that
//! both split: here two vias whose larger inner rings are too close.

use signex_types::pcb::LayerSizes;

use super::tests::{board, via};
use super::*;

const RULE: i64 = 200_000;

/// Two vias 0.9 mm apart, nets 1 and 2: 0.4 mm on the outer layers (the
/// first copy, 0.5 mm apart), 0.8 mm on the inner ones (0.1 mm apart).
fn inner_rings_too_close() -> signex_types::pcb::PcbBoard {
    let sized = |n: u128, x: f64, net: u32| {
        let mut v = via(n, (x, 0.0), net);
        v.layer_sizes = Some(LayerSizes::TopMiddleBottom {
            top: 0.4,
            middle: 0.8,
            bottom: 0.4,
        });
        v
    };
    board(vec![], vec![], vec![sized(1, 0.0, 1), sized(2, 0.9, 2)])
}

#[test]
fn a_breach_between_two_non_first_copies_is_found() {
    let report = run(&inner_rings_too_close(), &DrcRules::new(RULE));
    assert_eq!(report.count(ViolationKind::Clearance), 1, "{report:?}");
    let v = report
        .violations
        .iter()
        .find(|v| v.kind == ViolationKind::Clearance)
        .expect("the inner rings");
    assert_eq!(v.layers & 1, 0, "not on the top layer: {v:?}");
    assert!((99_000..=101_000).contains(&v.measured_nm), "{v:?}");
}
