//! The Nets panel's model stays linear in the board's nets: the chips
//! classify each net once and the pair lookup does not scan every net for
//! each net. Both are held by counts, not by a wall clock.

use signex_types::net_class::NetClass;
use signex_types::pcb::{NetDef, PcbBoard};
use uuid::Uuid;

use super::model::net_chips_counted;
use super::*;

fn board(nets: Vec<NetDef>) -> PcbBoard {
    let mut board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
    }))
    .expect("a board");
    board.nets = nets;
    board
}

fn net(number: u32, name: String) -> NetDef {
    NetDef { number, name }
}

#[test]
fn the_chips_classify_each_net_once() {
    const CLASSES: usize = 200;
    const NETS: usize = 4_000;
    let classes: Vec<NetClass> = (0..CLASSES)
        .map(|k| {
            let mut class = NetClass::named(format!("C{k}"));
            class.patterns.push(format!("C{k}_*"));
            class
        })
        .collect();
    let nets = (0..NETS)
        .map(|i| {
            let number = u32::try_from(i + 1).expect("a net number");
            net(number, format!("C{}_{i}", i % CLASSES))
        })
        .collect();
    let summary = PcbNetsSummary::of(&board(nets));
    let (chips, classified) = net_chips_counted(&summary, &classes);
    assert_eq!(
        classified, NETS,
        "one classification per net, not per class"
    );
    assert_eq!(chips.len(), 1 + CLASSES);
    assert_eq!(chips[0], (PcbNetChip::All, NETS));
    assert_eq!(
        chips[1],
        (PcbNetChip::Class("C0".to_owned()), NETS / CLASSES)
    );
    assert_eq!(
        chips[CLASSES],
        (
            PcbNetChip::Class(format!("C{}", CLASSES - 1)),
            NETS / CLASSES
        )
    );
}

/// Name pairs and one pair by a gapped class of two: the index passes over
/// the board's nets once to build and once for the class, and never once
/// per net asked.
#[test]
fn the_pairs_are_found_without_a_scan_per_net() {
    const PAIRS: u32 = 2_000;
    let mut nets: Vec<NetDef> = (0..PAIRS)
        .flat_map(|i| {
            [
                net(2 * i + 1, format!("S{i}_P")),
                net(2 * i + 2, format!("S{i}_N")),
            ]
        })
        .collect();
    nets.push(net(2 * PAIRS + 1, "LVDS_A".to_owned()));
    nets.push(net(2 * PAIRS + 2, "LVDS_B".to_owned()));
    let mut lvds = NetClass::named("LVDS");
    lvds.patterns.push("LVDS_*".to_owned());
    lvds.diff_pair_gap = 0.2;
    let board = board(nets);
    let summary = PcbNetsSummary::of(&board);
    let (summary, scans) = summary.with_pairs_counted(&board, &[lvds]);
    assert_eq!(scans, 2, "one pass to index, one for the class");
    assert_eq!(summary.pairs.len(), PAIRS as usize + 1);
    assert!(
        summary
            .pairs
            .iter()
            .any(|p| p.name == "S7" && p.positive == "S7_P" && p.negative == "S7_N")
    );
    assert!(
        summary
            .pairs
            .iter()
            .any(|p| p.positive == "LVDS_A" && p.negative == "LVDS_B")
    );
}
