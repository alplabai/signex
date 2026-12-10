//! The Nets panel's model stays linear in the board's nets: the chips
//! classify each net once and the pair lookup does not scan every net for
//! each net. The budgets are generous; the quadratic paths took minutes.

use std::time::{Duration, Instant};

use signex_types::net_class::NetClass;
use signex_types::pcb::{NetDef, PcbBoard};
use uuid::Uuid;

use super::model::net_chips;
use super::*;

fn board(nets: Vec<NetDef>) -> PcbBoard {
    let mut board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
    }))
    .expect("a board");
    board.nets = nets;
    board
}

#[test]
fn the_chips_classify_each_net_once() {
    const CLASSES: usize = 200;
    const NETS: usize = 4_000;
    let classes: Vec<NetClass> = (0..CLASSES)
        .map(|k| {
            let mut class = NetClass::named(&format!("C{k}"));
            class.patterns.push(format!("C{k}_*"));
            class
        })
        .collect();
    let nets = (0..NETS)
        .map(|i| NetDef {
            number: u32::try_from(i + 1).expect("a net number"),
            name: format!("C{}_{i}", i % CLASSES),
        })
        .collect();
    let summary = PcbNetsSummary::of(&board(nets));
    let started = Instant::now();
    let chips = net_chips(&summary, &classes);
    let took = started.elapsed();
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
    assert!(took < Duration::from_secs(3), "{took:?}");
}

#[test]
fn the_pairs_are_found_without_a_scan_per_net() {
    const PAIRS: u32 = 50_000;
    let nets = (0..PAIRS)
        .flat_map(|i| {
            [
                NetDef {
                    number: 2 * i + 1,
                    name: format!("S{i}_P"),
                },
                NetDef {
                    number: 2 * i + 2,
                    name: format!("S{i}_N"),
                },
            ]
        })
        .collect();
    let board = board(nets);
    let summary = PcbNetsSummary::of(&board);
    let started = Instant::now();
    let summary = summary.with_pairs(&board, &[]);
    let took = started.elapsed();
    assert_eq!(summary.pairs.len(), PAIRS as usize);
    assert!(
        summary
            .pairs
            .iter()
            .any(|p| p.name == "S7" && p.positive == "S7_P" && p.negative == "S7_N")
    );
    assert!(took < Duration::from_secs(2), "{took:?}");
}
