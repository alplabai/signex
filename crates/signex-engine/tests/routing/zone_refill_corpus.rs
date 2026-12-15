//! #3957: a drag refills only the pours the moved part can change, and the
//! result must equal filling the whole board again. A footprint is moved,
//! seeded: by a random step, onto a pour (of its net or another), onto two
//! overlapping pours of different priority, or to the board edge. A move
//! starts from the board with the part, as a drop does, or from the board
//! without it, as a drag preview does; each target is checked both ways.
//! Per PR every footprint of the fixed boards and three parts of
//! `tokay-lite-rev3-2`; the `#[ignore]`d release run takes eight seeded
//! parts of every routing corpus board, each target once per way (a fill
//! of the largest boards takes minutes, so every part of them takes days).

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

/// One checked move: footprint `index` goes to `target`, and the refill
/// starts from the board without it (`drag`) or with it (a drop).
#[derive(Debug, Clone, Copy)]
struct Move {
    index: usize,
    target: Target,
    drag: bool,
}

/// Every footprint once. The target turns with each footprint and the way
/// with every four, so each target is checked both ways.
fn every_footprint(board: &PcbBoard) -> Vec<Move> {
    (0..board.footprints.len())
        .map(|index| Move {
            index,
            target: TARGETS[index % TARGETS.len()],
            drag: (index / TARGETS.len()) % 2 == 1,
        })
        .collect()
}

/// Eight footprints `rng` picks: each target once as a drop and once as a
/// drag. None on a board without footprints.
fn sampled(board: &PcbBoard, rng: &mut Rng) -> Vec<Move> {
    let count = board.footprints.len();
    if count == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for target in TARGETS {
        for drag in [false, true] {
            let index = rng.below(count);
            out.push(Move {
                index,
                target,
                drag,
            });
        }
    }
    out
}

/// Every mismatch of `fixture`'s refills with its full fills over `moves`,
/// destinations drawn from `rng`.
fn mismatches(fixture: &Fixture, moves: &[Move], rng: &mut Rng) -> Vec<String> {
    let board = &fixture.board;
    let base = zone_fills(board);
    let mut out = Vec::new();
    for &Move {
        index,
        target,
        drag,
    } in moves
    {
        let from = board.footprints[index].position;
        let to = destination(board, from, target, rng);
        let mut after = board.clone();
        after.footprints[index].position = to;
        let full = zone_fills(&after);
        let refilled = if drag {
            let mut without = board.clone();
            without.footprints.remove(index);
            zone_fills_after(&without, &zone_fills(&without), &after)
        } else {
            zone_fills_after(board, &base, &after)
        };
        if refilled != full {
            out.push(mismatch(fixture, index, target, to, drag, &refilled, &full));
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
        .flat_map(|fixture| {
            let moves = every_footprint(&fixture.board);
            mismatches(fixture, &moves, &mut Rng::new(SEED))
        })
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
    let moves: Vec<Move> = every_footprint(&fixture.board)
        .into_iter()
        .filter(|m| picked.contains(&Some(m.index)))
        .collect();
    let faults = mismatches(&fixture, &moves, &mut Rng::new(SEED));
    assert!(faults.is_empty(), "{faults:#?}");
}

#[test]
#[ignore = "long: eight parts of every corpus board; run in release"]
fn a_refill_equals_the_full_fill_on_eight_parts_of_every_corpus_board() {
    let paths = corpus_paths();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let faults: Vec<String> = map_in_order(&paths, threads, |path| match load(path) {
        Some(fixture) => {
            let mut rng = Rng::new(SEED);
            let moves = sampled(&fixture.board, &mut rng);
            mismatches(&fixture, &moves, &mut rng)
        }
        None => Vec::new(),
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(faults.is_empty(), "{faults:#?}");
}
