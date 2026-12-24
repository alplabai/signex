//! Placements read from files that write them loosely: no assembly usage,
//! items in the other order, two length units, broken or far placements.

use super::{
    MAX_ASSEMBLY_DEPTH, MM, Order, assembly_rep, assert_bounds, at, axis, bounds, bounds_where,
    box_part, chain, file, one_part_with, placed, product, read, triangles, turned, warned,
};
use crate::step::units_tests::{BOX, INCH, context};

/// The root lists itself first in both relationships, but each
/// transformation names the part's placement first, and no usage tells
/// the order: the items fit only the other way round, so the part is the
/// side of the first item. The inch part keeps its own unit.
#[test]
fn a_reversed_relationship_with_the_part_item_first_and_no_usage() {
    let mut body = context(2000, INCH);
    body += &box_part(100, 1000, MM, at([0.0; 3]));
    body += &box_part(200, 2000, INCH, at([25.4, 0.0, 0.0]));
    body += &assembly_rep(500, 1000, &[510, 520]);
    body += &axis(510, turned([10.0, 0.0, 0.0]), MM);
    body += &axis(520, at([50.0, 0.0, 0.0]), MM);
    let order = Order::AssemblyFirstItemsSwapped;
    body += &placed(700, (170, 180), (500, 510), order, None);
    body += &placed(710, (270, 280), (500, 520), order, None);
    let result = read(&file(&body));
    assert!(
        !warned(&result, "ASSEMBLY"),
        "{:?}",
        result.unsupported_entities
    );
    assert_eq!(triangles(&result), 24);
    assert_bounds(
        bounds_where(&result, |p| p[0] < 20.0),
        [[8.0, 0.0, 0.0], [10.0, 1.0, 3.0]],
    );
    assert_bounds(
        bounds_where(&result, |p| p[0] > 20.0),
        [[24.6, 0.0, 0.0], [25.6, 2.0, 3.0]],
    );
}

/// One relationship and no usage: the standard order holds (the part's
/// first), without a report.
#[test]
fn a_relationship_without_usage_takes_the_standard_order() {
    let src = one_part_with(
        at([0.0; 3]),
        turned([10.0, 0.0, 0.0]),
        Order::PartFirst,
        None,
    );
    let result = read(&src);
    assert!(
        !warned(&result, "ASSEMBLY"),
        "{:?}",
        result.unsupported_entities
    );
    assert_bounds(bounds(&result), [[8.0, 0.0, 0.0], [10.0, 1.0, 3.0]]);
}

/// No usage, part first throughout. The root places four rows at y 0, 10,
/// 20 and 30; rows 1 and 2 each place the pin P, rows 3 and 4 the pin Q
/// (both pins at x 0 in their row). Each pin is drawn once per row.
#[test]
fn pins_shared_by_rows_are_placed_in_each_row() {
    let mut body = box_part(100, 1000, MM, at([0.0; 3]));
    body += &box_part(200, 1000, MM, at([0.0; 3]));
    let rows = [300, 400, 600, 800];
    let mut root_places = vec![505];
    body += &axis(505, at([0.0; 3]), MM);
    for (k, &row) in rows.iter().enumerate() {
        let (in_root, own, pin_at) = (510 + 10 * k as u32, row + 10, row + 20);
        root_places.push(in_root);
        body += &axis(in_root, at([0.0, 10.0 * k as f64, 0.0]), MM);
        body += &assembly_rep(row, 1000, &[own, pin_at]);
        body += &axis(own, at([0.0; 3]), MM);
        body += &axis(pin_at, at([0.0; 3]), MM);
        let pin = if k < 2 { (170, 180) } else { (270, 280) };
        let id = 3_000 + 20 * k as u32;
        body += &placed(id, (row, own), (500, in_root), Order::PartFirst, None);
        body += &placed(id + 10, pin, (row, pin_at), Order::PartFirst, None);
    }
    body += &assembly_rep(500, 1000, &root_places);
    let result = read(&file(&body));
    assert!(
        !warned(&result, "ASSEMBLY"),
        "{:?}",
        result.unsupported_entities
    );
    assert_eq!(triangles(&result), 48);
    for k in 0..4 {
        let y = 10.0 * f64::from(k);
        assert_bounds(
            bounds_where(&result, |p| p[1] >= y - 1.0 && p[1] <= y + 3.0),
            [[0.0, y, 0.0], [1.0, y + 2.0, 3.0]],
        );
    }
}

/// An mm root maps an inch part: the map origin is read in inches, the
/// target in mm.
#[test]
fn a_mapped_item_between_two_units_reads_each_in_its_own() {
    let mut body = context(2000, INCH);
    body += &box_part(100, 2000, INCH, at([25.4, 0.0, 0.0]));
    body += &assembly_rep(500, 1000, &[530]);
    body += &axis(510, at([10.0, 0.0, 0.0]), MM);
    body += "#520 = REPRESENTATION_MAP(#180,#170);\n#530 = MAPPED_ITEM('',#520,#510);\n";
    let result = read(&file(&body));
    assert_bounds(bounds(&result), [[-15.4, 0.0, 0.0], [-14.4, 2.0, 3.0]]);
}

/// The root places the part twice; one placement names nothing in the
/// file. The good copy is drawn, the broken one reported and missing, and
/// no copy is drawn where the part's own file puts it.
#[test]
fn a_part_with_one_good_and_one_broken_usage_draws_the_good_one() {
    let mut body = box_part(100, 1000, MM, at([0.0; 3]));
    body += &assembly_rep(500, 1000, &[510, 520]);
    body += &axis(510, at([5.0, 0.0, 0.0]), MM);
    body += &axis(520, at([20.0, 0.0, 0.0]), MM);
    body += &product(600, "root", 500);
    body += &product(610, "part", 170);
    let usage = Some((602, 612));
    body += &placed(700, (170, 180), (500, 510), Order::PartFirst, usage);
    body += &placed(710, (170, 180), (500, 520), Order::PartFirst, usage);
    let src = file(&body).replace(
        "ITEM_DEFINED_TRANSFORMATION('','',#180,#520)",
        "ITEM_DEFINED_TRANSFORMATION('','',#180,#99999)",
    );
    let result = read(&src);
    assert_eq!(triangles(&result), 12);
    assert_bounds(bounds(&result), [[5.0, 0.0, 0.0], [6.0, 2.0, 3.0]]);
    assert!(
        warned(&result, "a placement of part 'part'"),
        "{:?}",
        result.unsupported_entities
    );
    assert!(
        !warned(&result, "drawn where its own file puts it"),
        "{:?}",
        result.unsupported_entities
    );
}

/// A copy moved past the f32 range is dropped and its placement named;
/// the model still reads, with the copy that fits.
#[test]
fn a_copy_past_the_number_range_is_dropped_and_reported() {
    let mut body = box_part(100, 1000, MM, at([-3.0e38, 0.0, 0.0]));
    body += &assembly_rep(500, 1000, &[510, 520]);
    body += &axis(510, at([-3.0e38, 0.0, 0.0]), MM);
    body += &axis(520, at([3.0e38, 0.0, 0.0]), MM);
    body += &product(600, "root", 500);
    body += &product(610, "part", 170);
    let usage = Some((602, 612));
    body += &placed(700, (170, 180), (500, 510), Order::PartFirst, usage);
    body += &placed(710, (170, 180), (500, 520), Order::PartFirst, usage);
    let src = file(&body);
    let line = src
        .lines()
        .position(|l| l.starts_with("#711 = "))
        .expect("relationship #711")
        + 1;
    let result = read(&src);
    assert_eq!(triangles(&result), 12);
    assert_bounds(bounds(&result), [[0.0; 3], BOX]);
    let text = format!("copy placed at line {line} leaves the number range in mm; 6 faces");
    assert!(warned(&result, &text), "{:?}", result.unsupported_entities);
}

/// No usage, part first throughout. The root places S1 at x 0 and S2 at
/// x 20; S1 places P and Q (Q 10 mm up y); S2 places only P. P has two
/// partners, yet it is a part in both: three boxes.
#[test]
fn a_part_in_two_sub_assemblies_is_placed_in_both() {
    let mut body = box_part(100, 1000, MM, at([0.0; 3]));
    body += &box_part(200, 1000, MM, at([0.0; 3]));
    body += &assembly_rep(500, 1000, &[505, 510, 520]);
    body += &axis(505, at([0.0; 3]), MM);
    body += &axis(510, at([0.0; 3]), MM);
    body += &axis(520, at([20.0, 0.0, 0.0]), MM);
    body += &assembly_rep(300, 1000, &[310, 320, 330]);
    body += &axis(310, at([0.0; 3]), MM);
    body += &axis(320, at([0.0; 3]), MM);
    body += &axis(330, at([0.0, 10.0, 0.0]), MM);
    body += &assembly_rep(400, 1000, &[410, 420]);
    body += &axis(410, at([0.0; 3]), MM);
    body += &axis(420, at([0.0; 3]), MM);
    let order = Order::PartFirst;
    body += &placed(700, (300, 310), (500, 510), order, None);
    body += &placed(710, (400, 410), (500, 520), order, None);
    body += &placed(720, (170, 180), (300, 320), order, None);
    body += &placed(730, (270, 280), (300, 330), order, None);
    body += &placed(740, (170, 180), (400, 420), order, None);
    let result = read(&file(&body));
    assert!(
        !warned(&result, "ASSEMBLY"),
        "{:?}",
        result.unsupported_entities
    );
    assert_eq!(triangles(&result), 36);
    assert_bounds(
        bounds_where(&result, |p| p[0] < 10.0 && p[1] < 5.0),
        [[0.0; 3], BOX],
    );
    assert_bounds(
        bounds_where(&result, |p| p[1] > 5.0),
        [[0.0, 10.0, 0.0], [1.0, 12.0, 3.0]],
    );
    assert_bounds(
        bounds_where(&result, |p| p[0] > 10.0),
        [[20.0, 0.0, 0.0], [21.0, 2.0, 3.0]],
    );
}

/// A limit cuts off only what lies below it: a pair of parts that place
/// only each other, beside an assembly too deep, is still drawn where its
/// file puts it and reported.
#[test]
fn a_limit_does_not_drop_parts_it_did_not_cut() {
    let mut pair = box_part(700_000, 1000, MM, at([0.0; 3]));
    pair += &assembly_rep(800_000, 1000, &[800_010]);
    pair += &axis(800_010, at([5.0, 0.0, 0.0]), MM);
    let (part, other) = ((700_070, 700_080), (800_000, 800_010));
    pair += &placed(810_000, part, other, Order::PartFirst, None);
    pair += &placed(820_000, other, part, Order::PartFirst, None);
    let src = chain(MAX_ASSEMBLY_DEPTH as u32 + 1).replace("ENDSEC;", &format!("{pair}ENDSEC;"));
    let result = read(&src);
    let limit = format!("deeper than {MAX_ASSEMBLY_DEPTH} levels");
    assert!(warned(&result, &limit), "{:?}", result.unsupported_entities);
    assert!(
        warned(&result, "no assembly reaches it"),
        "{:?}",
        result.unsupported_entities
    );
    // The chain's second box at x 50 and the pair's box where it is filed;
    // the deep part is left out.
    assert_eq!(triangles(&result), 24);
    assert_bounds(bounds_where(&result, |p| p[0] < 10.0), [[0.0; 3], BOX]);
}
