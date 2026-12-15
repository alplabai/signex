//! #3957: a drag refills only the pours the moved part can change, and the
//! result must equal filling the whole board again. Each footprint of a
//! board is moved once, seeded: by a random step, onto a pour (of its net
//! or another), onto two overlapping pours of different priority, or to the
//! board edge. Half the moves start from the board with the part, as a drop
//! does; the other half from the board without it, as a drag preview does.
//! Every routing corpus board is `#[ignore]`d for the scheduled release
//! run; per PR the fixed boards and three parts of `tokay-lite-rev3-2`.

use pcb_geom::{ZoneFills, zone_fills, zone_fills_after};
use signex_types::pcb::{PcbBoard, Point};

use crate::fixtures::{self, Corpus, Fixture, corpus_paths, load};
use crate::rng::Rng;
use crate::workers::map_in_order;

const SEED: u64 = 0x3957;

/// Where a footprint is moved to.
#[derive(Debug, Clone, Copy)]
enum Target {
    Step,
    OntoPour,
    OntoOverlap,
    BoardEdge,
}

const TARGETS: [Target; 4] = [
    Target::Step,
    Target::OntoPour,
    Target::OntoOverlap,
    Target::BoardEdge,
];

/// The box `(lo, hi)` of an outline.
fn bounds(points: &[Point]) -> Option<(Point, Point)> {
    let first = *points.first()?;
    let (mut lo, mut hi) = (first, first);
    for p in points {
        lo = Point::new(lo.x.min(p.x), lo.y.min(p.y));
        hi = Point::new(hi.x.max(p.x), hi.y.max(p.y));
    }
    Some((lo, hi))
}

/// The middle of an outline's box.
fn centre(points: &[Point]) -> Option<Point> {
    let (lo, hi) = bounds(points)?;
    Some(Point::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0))
}

/// The middle of where two pours of different priority on one layer
/// overlap, by their boxes.
fn overlaps(board: &PcbBoard) -> Vec<Point> {
    let pours: Vec<_> = board.zones.iter().filter(|z| z.is_pour()).collect();
    let mut out = Vec::new();
    for (i, a) in pours.iter().enumerate() {
        for b in &pours[i + 1..] {
            if a.layer != b.layer || a.priority == b.priority {
                continue;
            }
            let (Some((alo, ahi)), Some((blo, bhi))) = (bounds(&a.outline), bounds(&b.outline))
            else {
                continue;
            };
            let lo = Point::new(alo.x.max(blo.x), alo.y.max(blo.y));
            let hi = Point::new(ahi.x.min(bhi.x), ahi.y.min(bhi.y));
            if lo.x < hi.x && lo.y < hi.y {
                out.push(Point::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0));
            }
        }
    }
    out
}

/// Where `target` takes a footprint now at `from`.
fn destination(board: &PcbBoard, from: Point, target: Target, rng: &mut Rng) -> Point {
    let step = |rng: &mut Rng| {
        Point::new(
            from.x + rng.offset_mm(5.0, 0.05),
            from.y + rng.offset_mm(5.0, 0.05),
        )
    };
    let pours: Vec<Point> = board
        .zones
        .iter()
        .filter(|z| z.is_pour())
        .filter_map(|z| centre(&z.outline))
        .collect();
    let picked = match target {
        Target::Step => None,
        Target::OntoPour => rng.pick(&pours).copied(),
        Target::OntoOverlap => rng.pick(&overlaps(board)).copied(),
        Target::BoardEdge => rng.pick(&board.outline).copied(),
    };
    picked.unwrap_or_else(|| step(rng))
}

/// Every mismatch of `fixture`'s refills with its full fills, over the
/// footprints `pick` takes.
fn mismatches(fixture: &Fixture, pick: impl Fn(usize) -> bool) -> Vec<String> {
    let board = &fixture.board;
    let base = zone_fills(board);
    let mut rng = Rng::new(SEED);
    let mut out = Vec::new();
    for (i, footprint) in board.footprints.iter().enumerate() {
        let target = TARGETS[i % TARGETS.len()];
        let to = destination(board, footprint.position, target, &mut rng);
        if !pick(i) {
            continue;
        }
        let mut after = board.clone();
        after.footprints[i].position = to;
        let full = zone_fills(&after);
        let drag = i % 2 == 1;
        let refilled = if drag {
            let mut without = board.clone();
            without.footprints.remove(i);
            zone_fills_after(&without, &zone_fills(&without), &after)
        } else {
            zone_fills_after(board, &base, &after)
        };
        if refilled != full {
            out.push(mismatch(fixture, i, target, to, drag, &refilled, &full));
        }
    }
    out
}

fn mismatch(
    fixture: &Fixture,
    i: usize,
    target: Target,
    to: Point,
    drag: bool,
    refilled: &ZoneFills,
    full: &ZoneFills,
) -> String {
    let differ: Vec<usize> = (0..fixture.board.zones.len())
        .filter(|&z| refilled.of(z) != full.of(z) || refilled.unfilled(z) != full.unfilled(z))
        .collect();
    format!(
        "{}: footprint {} ({}) {target:?} to ({}, {}), from the board {}: pours {differ:?} differ (seed {SEED:#x})",
        fixture.name,
        i,
        fixture.board.footprints[i].reference,
        to.x,
        to.y,
        if drag { "without it" } else { "with it" },
    )
}

#[test]
fn a_refill_equals_the_full_fill_on_the_fixed_boards() {
    let faults: Vec<String> = fixtures::boards(Corpus::None)
        .iter()
        .flat_map(|fixture| mismatches(fixture, |_| true))
        .collect();
    assert!(faults.is_empty(), "{faults:#?}");
}

/// Three parts of the board #3957 was measured on (C25 among them), in
/// the debug profile; every part is the ignored test's.
#[test]
fn a_refill_equals_the_full_fill_on_three_parts_of_tokay() {
    let path = corpus_paths()
        .into_iter()
        .find(|p| p.file_stem().is_some_and(|s| s == "tokay-lite-rev3-2"));
    let Some(fixture) = path.as_deref().and_then(load) else {
        eprintln!("tokay-lite-rev3-2: not in the tree or a Git LFS pointer; skipped");
        return;
    };
    let footprints = &fixture.board.footprints;
    let c25 = footprints.iter().position(|f| f.reference == "C25");
    let picked = [c25, Some(0), Some(footprints.len() / 2)];
    let faults = mismatches(&fixture, |i| picked.contains(&Some(i)));
    assert!(faults.is_empty(), "{faults:#?}");
}

#[test]
#[ignore = "long: every footprint of every corpus board; run in release"]
fn a_refill_equals_the_full_fill_on_every_corpus_board() {
    let paths = corpus_paths();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let faults: Vec<String> = map_in_order(&paths, threads, |path| match load(path) {
        Some(fixture) => mismatches(&fixture, |_| true),
        None => Vec::new(),
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(faults.is_empty(), "{faults:#?}");
}
