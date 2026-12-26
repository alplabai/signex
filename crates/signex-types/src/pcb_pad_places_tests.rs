//! #4244: two lands are the same copper when every pad number sits at the
//! same places to the micrometre; a moved, added or removed number counts.

use super::*;

fn places(pads: &[(&'static str, f64, f64)]) -> PadPlaces {
    PadPlaces::from_places(pads.iter().map(|(n, x, y)| (*n, Point::new(*x, *y))))
}

const SOT23: [(&str, f64, f64); 3] = [("1", -0.95, 1.0), ("2", 0.95, 1.0), ("3", 0.0, -1.0)];

#[test]
fn the_same_land_moves_no_number() {
    assert_eq!(places(&SOT23).moved_numbers(&places(&SOT23)), 0);
}

#[test]
fn a_place_under_half_a_micrometre_away_is_the_same_place() {
    let near = [("1", -0.9504, 1.0), ("2", 0.95, 1.0004), ("3", 0.0, -1.0)];
    assert_eq!(places(&SOT23).moved_numbers(&places(&near)), 0);
}

#[test]
fn the_order_of_the_pads_does_not_matter() {
    let shuffled = [SOT23[2], SOT23[0], SOT23[1]];
    assert_eq!(places(&SOT23).moved_numbers(&places(&shuffled)), 0);
}

#[test]
fn each_moved_number_counts_once() {
    let mirrored = [("1", -0.95, -1.0), ("2", 0.95, -1.0), ("3", 0.0, 1.0)];
    assert_eq!(places(&SOT23).moved_numbers(&places(&mirrored)), 3);
    let one = [("1", -0.95, 1.0), ("2", 0.95, 1.0), ("3", 0.0, -1.2)];
    assert_eq!(places(&SOT23).moved_numbers(&places(&one)), 1);
}

#[test]
fn an_added_or_removed_number_counts_as_moved() {
    let added = [SOT23[0], SOT23[1], SOT23[2], ("4", 0.0, 0.0)];
    assert_eq!(places(&SOT23).moved_numbers(&places(&added)), 1);
    assert_eq!(places(&added).moved_numbers(&places(&SOT23)), 1);
}

#[test]
fn a_second_pad_under_a_number_counts_as_moved() {
    let twice = [SOT23[0], SOT23[1], SOT23[2], ("3", 0.0, 0.5)];
    assert_eq!(places(&SOT23).moved_numbers(&places(&twice)), 1);
}

#[test]
fn two_swapped_numbers_both_move() {
    let swapped = [("2", -0.95, 1.0), ("1", 0.95, 1.0), ("3", 0.0, -1.0)];
    assert_eq!(places(&SOT23).moved_numbers(&places(&swapped)), 2);
}
