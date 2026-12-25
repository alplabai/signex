//! #3971: the app's board job runs `pcb_geom::fills_and_rats_on` off the update
//! loop. It must compute what the inline refresh computed before, in the
//! same order from the same inputs: a full fill on open, a refill from the
//! last board after an edit, then the ratsnest through the fills, then the
//! counts. And a refill's lines and counts equal those of a full fill. Per
//! PR the fixed boards; the `#[ignore]`d release run takes every routing
//! corpus board (the largest take about a minute each).

use pcb_geom::{
    FillsAndRats, Workers, ZoneFills, connection_counts, fills_and_rats, fills_and_rats_on,
    ratsnest_with_fills, zone_fills, zone_fills_after,
};
use signex_types::pcb::PcbBoard;

use crate::fixtures::{self, Corpus, Fixture, corpus_paths, load};
use crate::workers::map_in_order;

/// What the app's inline refresh computed before #3971, step by step: a
/// deliberate copy of that old sequence, so the job's work is pinned to the
/// same computation as before, not to itself.
fn inline(board: &PcbBoard, base: Option<(&PcbBoard, &ZoneFills)>) -> FillsAndRats {
    let fills = match base {
        Some((before, before_fills)) => zone_fills_after(before, before_fills, board),
        None => zone_fills(board),
    };
    let lines = ratsnest_with_fills(board, &fills);
    let counts = connection_counts(board, &fills, &lines);
    FillsAndRats {
        fills,
        lines,
        counts,
    }
}

/// Workers whose last job ends first: the job runs its parts on several
/// threads (#4139), so their order must not matter.
struct LastFirst;

impl Workers for LastFirst {
    fn run(&self, count: usize, job: &(dyn Fn(usize) + Sync)) {
        (0..count).rev().for_each(job);
    }
}

/// Every mismatch on `fixture`: opened, then its first footprint moved
/// 2 mm and refilled from the opened board.
fn mismatches(fixture: &Fixture) -> Vec<String> {
    let board = &fixture.board;
    let name = &fixture.name;
    let mut out = Vec::new();
    let opened = fills_and_rats_on(board, None, &LastFirst);
    if opened != inline(board, None) {
        out.push(format!(
            "{name}: the job's open differs from the inline one"
        ));
    }
    if board.footprints.is_empty() {
        return out;
    }
    let mut moved = board.clone();
    moved.footprints[0].position.x += 2.0;
    let base = Some((board, &opened.fills));
    let edited = fills_and_rats_on(&moved, base, &LastFirst);
    if edited != inline(&moved, base) {
        out.push(format!(
            "{name}: the job's edit differs from the inline one"
        ));
    }
    if edited != fills_and_rats(&moved, None) {
        out.push(format!("{name}: the refill differs from a full pass"));
    }
    out
}

#[test]
fn the_board_job_computes_what_the_inline_refresh_did_on_the_fixed_boards() {
    let faults: Vec<String> = fixtures::boards(Corpus::None)
        .iter()
        .flat_map(mismatches)
        .collect();
    assert!(faults.is_empty(), "{faults:#?}");
}

#[test]
#[ignore = "long: every routing corpus board; run in release"]
fn the_board_job_computes_what_the_inline_refresh_did_on_every_corpus_board() {
    let paths = corpus_paths();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let faults: Vec<String> = map_in_order(&paths, threads, |path| {
        load(path)
            .map(|fixture| mismatches(&fixture))
            .unwrap_or_default()
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(faults.is_empty(), "{faults:#?}");
}
