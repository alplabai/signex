//! `passes_strictly_through` answers exactly `!through(k).is_empty()`, and
//! `bare_t_keys` built on it gives exactly the set the listing gave (#3946):
//! hand cases for each shape, seeded random sheets of coinciding wires, the
//! rubber-band random cases and every corpus sheet.

use std::collections::HashSet;

use signex_net::{pt_key, uf::Key};
use signex_types::schematic::{Junction, Point, SchematicSheet, Wire};

use super::WireLines;
use crate::rubber_band_tests::{Lcg, random_case};
use crate::transform::pin_junctions::symbol_pin_tips;
use crate::transform::{bare_t_keys, bare_tap_owners};

/// `bare_t_keys` as it was: a wire end with no dot where the listing of the
/// wires through it is not empty.
fn bare_t_keys_by_listing(sheet: &SchematicSheet) -> HashSet<Key> {
    let dots: HashSet<Key> = sheet
        .junctions
        .iter()
        .map(|j| pt_key(&j.position))
        .collect();
    let lines = WireLines::of(&sheet.wires);
    (sheet.wires.iter())
        .flat_map(|wire| [pt_key(&wire.start), pt_key(&wire.end)])
        .filter(|k| !dots.contains(k) && !lines.through(*k).is_empty())
        .collect()
}

/// `bare_tap_owners`' keys as they were, by the listing.
fn bare_tap_keys_by_listing(sheet: &SchematicSheet) -> HashSet<Key> {
    let dots: HashSet<Key> = sheet
        .junctions
        .iter()
        .map(|j| pt_key(&j.position))
        .collect();
    let lines = WireLines::of(&sheet.wires);
    (sheet.symbols.iter())
        .flat_map(|symbol| symbol_pin_tips(sheet, symbol))
        .map(|tip| pt_key(&tip))
        .filter(|k| !dots.contains(k) && !lines.through(*k).is_empty())
        .collect()
}

fn wire(a: (f64, f64), b: (f64, f64)) -> Wire {
    Wire {
        uuid: uuid::Uuid::now_v7(),
        start: Point::new(a.0, a.1),
        end: Point::new(b.0, b.1),
        ..Default::default()
    }
}

fn dot(at: (f64, f64)) -> Junction {
    Junction {
        uuid: uuid::Uuid::now_v7(),
        position: Point::new(at.0, at.1),
        ..Junction::default()
    }
}

fn sheet_of(wires: Vec<Wire>, dots: Vec<Junction>) -> SchematicSheet {
    SchematicSheet {
        wires,
        junctions: dots,
        ..SchematicSheet::default()
    }
}

fn key(x: f64, y: f64) -> Key {
    pt_key(&Point::new(x, y))
}

/// Every wire end, every pin tip, and every point of a 1.25 mm lattice
/// over `extent` mm, each asked both ways; then both T-key sets compared.
fn assert_same(sheet: &SchematicSheet, extent: f64, what: &str) {
    let lines = WireLines::of(&sheet.wires);
    let mut keys: Vec<Key> = (sheet.wires.iter())
        .flat_map(|w| [pt_key(&w.start), pt_key(&w.end)])
        .collect();
    keys.extend(
        (sheet.symbols.iter())
            .flat_map(|symbol| symbol_pin_tips(sheet, symbol))
            .map(|tip| pt_key(&tip)),
    );
    let steps = (extent / 1.25) as i64;
    for i in -1..=steps + 1 {
        for j in -1..=steps + 1 {
            keys.push(key(1.25 * i as f64, 1.25 * j as f64));
        }
    }
    for k in keys {
        assert_eq!(
            lines.passes_strictly_through(k),
            !lines.through(k).is_empty(),
            "{what} at {k:?}"
        );
    }
    assert_eq!(bare_t_keys(sheet), bare_t_keys_by_listing(sheet), "{what}");
    let owners: HashSet<Key> = bare_tap_owners(sheet).into_keys().collect();
    assert_eq!(owners, bare_tap_keys_by_listing(sheet), "{what}");
}

#[test]
fn a_t_without_a_dot_is_bare_and_with_one_is_not() {
    let run = wire((0.0, 10.0), (20.0, 10.0));
    let stem = wire((10.0, 10.0), (10.0, 0.0));
    let bare = sheet_of(vec![run.clone(), stem.clone()], vec![]);
    assert_eq!(bare_t_keys(&bare), HashSet::from([key(10.0, 10.0)]));
    assert_same(&bare, 20.0, "bare T");
    let dotted = sheet_of(vec![run, stem], vec![dot((10.0, 10.0))]);
    assert!(bare_t_keys(&dotted).is_empty());
    assert_same(&dotted, 20.0, "dotted T");
}

#[test]
fn a_crossing_has_no_end_inside_a_wire() {
    let sheet = sheet_of(
        vec![
            wire((0.0, 10.0), (20.0, 10.0)),
            wire((10.0, 0.0), (10.0, 20.0)),
        ],
        vec![],
    );
    assert!(bare_t_keys(&sheet).is_empty());
    let lines = WireLines::of(&sheet.wires);
    assert!(lines.passes_strictly_through(key(10.0, 10.0)), "both pass");
    assert_same(&sheet, 20.0, "crossing");
}

#[test]
fn wires_touching_end_to_end_pass_through_nothing() {
    let sheet = sheet_of(
        vec![
            wire((0.0, 10.0), (10.0, 10.0)),
            wire((10.0, 10.0), (20.0, 10.0)),
        ],
        vec![],
    );
    assert!(bare_t_keys(&sheet).is_empty());
    assert!(!WireLines::of(&sheet.wires).passes_strictly_through(key(10.0, 10.0)));
    assert_same(&sheet, 20.0, "touching");
}

#[test]
fn overlapping_collinear_wires_put_each_inner_end_inside_the_other() {
    let sheet = sheet_of(
        vec![
            wire((0.0, 10.0), (15.0, 10.0)),
            wire((20.0, 10.0), (5.0, 10.0)),
        ],
        vec![],
    );
    assert_eq!(
        bare_t_keys(&sheet),
        HashSet::from([key(15.0, 10.0), key(5.0, 10.0)])
    );
    assert_same(&sheet, 20.0, "overlap");
}

/// A short wire nested in a long one: the long one's reach, not the short
/// one's, decides the points past the short one's end.
#[test]
fn a_nested_short_wire_does_not_hide_the_long_one() {
    let sheet = sheet_of(
        vec![
            wire((0.0, 10.0), (20.0, 10.0)),
            wire((2.5, 10.0), (5.0, 10.0)),
            wire((15.0, 0.0), (15.0, 10.0)),
        ],
        vec![],
    );
    let lines = WireLines::of(&sheet.wires);
    assert!(lines.passes_strictly_through(key(15.0, 10.0)));
    assert!(!lines.passes_strictly_through(key(20.0, 10.0)), "an end");
    assert!(!lines.passes_strictly_through(key(0.0, 10.0)), "an end");
    assert_same(&sheet, 20.0, "nested");
}

#[test]
fn a_zero_length_wire_passes_through_nothing() {
    let sheet = sheet_of(
        vec![wire((5.0, 5.0), (5.0, 5.0)), wire((0.0, 5.0), (10.0, 5.0))],
        vec![],
    );
    assert_eq!(bare_t_keys(&sheet), HashSet::from([key(5.0, 5.0)]));
    assert_same(&sheet, 10.0, "zero length");
}

#[test]
fn a_slanted_wire_is_asked_point_by_point() {
    let sheet = sheet_of(
        vec![
            wire((0.0, 0.0), (10.0, 10.0)),
            wire((5.0, 5.0), (5.0, 15.0)),
            wire((0.0, 10.0), (10.0, 5.0)),
        ],
        vec![],
    );
    assert!(bare_t_keys(&sheet).contains(&key(5.0, 5.0)));
    assert_same(&sheet, 15.0, "slanted");
}

#[test]
fn an_end_on_a_dot_is_not_bare() {
    let sheet = sheet_of(
        vec![
            wire((0.0, 0.0), (0.0, 20.0)),
            wire((0.0, 10.0), (10.0, 10.0)),
        ],
        vec![dot((0.0, 10.0))],
    );
    assert!(bare_t_keys(&sheet).is_empty());
    assert_same(&sheet, 20.0, "dot");
}

/// Wires on a coarse lattice so they overlap, touch, cross, nest, end on one
/// another and on dots; some zero-length, some slanted.
fn random_sheet(rng: &mut Lcg) -> SchematicSheet {
    let at = |rng: &mut Lcg| 2.5 * rng.next(9) as f64;
    let mut wires = Vec::new();
    for _ in 0..(1 + rng.next(14)) {
        let a = (at(rng), at(rng));
        let b = match rng.next(10) {
            0..=3 => (at(rng), a.1),
            4..=7 => (a.0, at(rng)),
            8 => a,
            _ => (at(rng), at(rng)),
        };
        wires.push(wire(a, b));
    }
    let mut dots = Vec::new();
    for _ in 0..rng.next(4) {
        let w = &wires[rng.next(wires.len() as u64) as usize];
        let on = if rng.next(2) == 0 { w.start } else { w.end };
        dots.push(dot((on.x, on.y)));
    }
    if rng.next(3) == 0 {
        dots.push(dot((at(rng), at(rng))));
    }
    sheet_of(wires, dots)
}

#[test]
fn the_predicate_and_the_t_keys_match_the_listing_on_random_sheets() {
    let mut rng = Lcg(3946);
    let mut bare = 0;
    for case in 0..400 {
        let sheet = random_sheet(&mut rng);
        bare += usize::from(!bare_t_keys(&sheet).is_empty());
        assert_same(&sheet, 20.0, &format!("random sheet {case}"));
    }
    assert!(bare >= 80, "too few sheets with a bare T: {bare}");
}

#[test]
fn the_predicate_and_the_t_keys_match_the_listing_on_rubber_band_cases() {
    let mut rng = Lcg(3946);
    let mut cases = 0;
    for _ in 0..300 {
        let Some(case) = random_case(&mut rng) else {
            continue;
        };
        cases += 1;
        assert_same(&case.sheet, 80.0, &format!("rubber-band case {cases}"));
    }
    assert!(cases >= 100, "{cases}");
}

#[test]
fn the_t_keys_match_the_listing_on_the_corpus() {
    let paths = crate::move_fold_local_tests::corpus_sheets();
    assert!(paths.len() >= 30, "corpus not found: {}", paths.len());
    let mut opened = 0;
    for path in &paths {
        let Ok(engine) = crate::Engine::open(path) else {
            continue;
        };
        opened += 1;
        assert_same(engine.document(), 0.0, &path.display().to_string());
    }
    assert!(opened > 0, "no corpus sheet opened");
}
