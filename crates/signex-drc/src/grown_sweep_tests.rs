//! #4335: a run sweeps each pad's grown openings once, for the mask checks
//! and both opening lists together, never once per check.

use signex_types::pcb::{PadType, PcbBoard};
use signex_types::violation::Severity;

use super::grown::take_swept;
use super::tests::{board, footprint, pad};
use super::*;

/// U1 with two surface pads, and one free pad: three pads.
fn three_pads() -> PcbBoard {
    let pads = vec![
        pad(1, (0.0, 0.0), 1, PadType::Smd, "TopCopper"),
        pad(2, (3.0, 0.0), 2, PadType::Smd, "TopCopper"),
    ];
    let mut b = board(vec![footprint(1, pads)], vec![], vec![]);
    b.free
        .pads
        .push(pad(3, (6.0, 0.0), 3, PadType::Smd, "TopCopper"));
    b
}

#[test]
fn a_run_sweeps_each_pad_once() {
    let b = three_pads();
    // The mask sliver check is on, so every reader of the sweep runs.
    let rule = UserRule {
        name: "mask".into(),
        severity: Severity::Error,
        message: None,
        nets: NetScope::Board,
        layers: None,
        pair: None,
        limits: vec![Limit::MinMaskSliver(100_000)],
    };
    let rules = DrcRules::new(200_000).with_user_rules(&b, &[], vec![rule]);
    take_swept();
    let _ = run(&b, &rules);
    assert_eq!(take_swept(), 3);
}
