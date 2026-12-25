//! #4139: a pour keeps its whole clearance from each pour filled before it,
//! in the copper the exports write. The gap is measured edge to edge by the
//! check's `FillIndex`, not by the polygon library that made the copper;
//! pours that cross, or lie one in the other, count as touching. Per PR the
//! fixed boards; the `#[ignore]`d release run takes every corpus board.

use pcb_geom::{FillIndex, OneWorker, mm_to_nm, pour_fill_order, zone_fills_for_output};

use crate::fixtures::{self, Corpus, Fixture};
use crate::workers::map_in_order;

/// How many pairs of pours of `fixture` that must keep clear of each other
/// come near, and those nearer than the later pour's clearance plus `extra`
/// nm.
fn measured(fixture: &Fixture, extra: i64) -> (usize, Vec<String>) {
    let board = &fixture.board;
    let fills = zone_fills_for_output(board);
    // The pours with copper, in the order they fill, and their clearances.
    let pours: Vec<(usize, i64)> = (pour_fill_order(board).into_iter())
        .filter(|&zone| fills.of(zone).is_some_and(|fill| !fill.pieces.is_empty()))
        .map(|zone| {
            let clearance = board.zones[zone].pour_clearance_mm(board);
            (zone, mm_to_nm(clearance, "clearance").expect("a length"))
        })
        .collect();
    let copper = pours.iter().filter_map(|&(zone, _)| fills.of(zone));
    let index = FillIndex::new(
        copper.map(|fill| (fill.layers, fill.pieces.as_slice())),
        &OneWorker,
    );
    let reach = pours.iter().map(|&(_, by)| by).max().unwrap_or(0) + extra;
    let net = |at: usize| board.zones[pours[at].0].net;
    let cleared = |earlier, later| net(later) == 0 || net(earlier) != net(later);
    let near = index.near_pairs(reach, cleared, &OneWorker);
    let faults = (near.iter())
        .filter(|(_, gap)| {
            let limit = pours[gap.fill].1 + extra;
            gap.touches || gap.separation.is_some_and(|gap| gap.is_under(limit))
        })
        .map(|(earlier, gap)| {
            format!(
                "{}: pour {} (clearance {} nm) is {:?} nm from pour {}, touches: {}",
                fixture.name,
                pours[gap.fill].0,
                pours[gap.fill].1,
                gap.separation.map(|gap| gap.distance_nm()),
                pours[*earlier].0,
                gap.touches,
            )
        })
        .collect();
    (near.len(), faults)
}

/// Checks every pair of near pours of `fixtures`; how many there are.
fn check(fixtures: &[Fixture]) -> usize {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let results = map_in_order(fixtures, threads, |fixture| measured(fixture, 0));
    let faults: Vec<&String> = results.iter().flat_map(|(_, faults)| faults).collect();
    assert!(faults.is_empty(), "{faults:#?}");
    results.iter().map(|(pairs, _)| pairs).sum()
}

#[test]
fn a_pour_keeps_its_clearance_from_earlier_pours_on_the_fixed_boards() {
    let poured = fixtures::poured_boards();
    assert!(!poured.is_empty());
    assert!(check(&poured) >= poured.len(), "each board has near pours");
}

#[test]
#[ignore = "long: every corpus board; run in release"]
fn a_pour_keeps_its_clearance_from_earlier_pours_on_every_corpus_board() {
    let boards = fixtures::boards(Corpus::All);
    let pairs = check(&boards);
    eprintln!("{pairs} pairs of near pours on {} boards", boards.len());
    if boards.len() == fixtures::boards(Corpus::None).len() {
        eprintln!("no corpus board was loaded; only the fixed boards were measured");
        return;
    }
    // The measurement sees a gap that is too small: asked for 1 µm more than
    // its clearance, a pour that fills up to another one is too near.
    let too_near = |fixture: &Fixture| !measured(fixture, 1_000).1.is_empty();
    assert!(boards.iter().any(too_near), "no pour lies at its clearance");
}
