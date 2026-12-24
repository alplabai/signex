//! Placements read from files that write them loosely: no assembly usage,
//! items in the other order, two length units, broken or far placements.

use super::{
    MM, Order, assembly_rep, assert_bounds, at, axis, bounds, bounds_where, box_part, file,
    one_part_with, placed, product, read, triangles, turned, warned,
};
use crate::step::units_tests::{BOX, INCH, context};

/// The root lists itself first in both relationships, but each
/// transformation names the part's placement first, and no usage tells
/// the order: the root holds two parts, so it is the assembly, and the
/// items are taken where they are. The inch part keeps its own unit.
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

/// One relationship and no usage: nothing tells which side is the
/// assembly's. The part's is taken to be first, and the report says so.
#[test]
fn a_relationship_whose_order_nothing_tells_is_reported() {
    let src = one_part_with(
        at([0.0; 3]),
        turned([10.0, 0.0, 0.0]),
        Order::PartFirst,
        None,
    );
    let result = read(&src);
    assert!(
        warned(&result, "1 placements name no assembly usage"),
        "{:?}",
        result.unsupported_entities
    );
    assert_bounds(bounds(&result), [[8.0, 0.0, 0.0], [10.0, 1.0, 3.0]]);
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
