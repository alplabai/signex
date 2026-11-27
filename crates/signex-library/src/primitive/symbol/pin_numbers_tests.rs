//! The per-body-style duplicate pin number rule (#2748).

use super::pin_numbers::duplicate_pin_numbers;
use super::{BODY_ALTERNATE, BODY_COMMON, BODY_NORMAL};

#[test]
fn the_same_number_on_the_normal_and_the_de_morgan_body_is_no_duplicate() {
    let pins = [
        ("1", BODY_NORMAL),
        ("2", BODY_NORMAL),
        ("1", BODY_ALTERNATE),
        ("2", BODY_ALTERNATE),
    ];
    assert_eq!(duplicate_pin_numbers(pins), [false; 4]);
}

#[test]
fn the_same_number_twice_on_one_body_is_a_duplicate() {
    let pins = [
        ("1", BODY_NORMAL),
        ("1", BODY_ALTERNATE),
        ("1", BODY_ALTERNATE),
    ];
    assert_eq!(duplicate_pin_numbers(pins), [false, true, true]);
}

#[test]
fn a_symbol_without_a_de_morgan_body_flags_a_repeated_number() {
    let pins = [("1", BODY_NORMAL), ("2", BODY_NORMAL), (" 1 ", BODY_NORMAL)];
    assert_eq!(duplicate_pin_numbers(pins), [true, false, true]);
}

#[test]
fn a_common_pin_clashes_with_the_same_number_on_either_body() {
    let on_normal = [("5", BODY_COMMON), ("5", BODY_NORMAL)];
    assert_eq!(duplicate_pin_numbers(on_normal), [true, true]);
    let on_alternate = [("5", BODY_COMMON), ("5", BODY_ALTERNATE)];
    assert_eq!(duplicate_pin_numbers(on_alternate), [true, true]);
    let alone = [
        ("5", BODY_COMMON),
        ("6", BODY_NORMAL),
        ("6", BODY_ALTERNATE),
    ];
    assert_eq!(duplicate_pin_numbers(alone), [false, false, false]);
}

#[test]
fn an_empty_number_is_never_a_duplicate() {
    let pins = [("", BODY_NORMAL), ("  ", BODY_NORMAL)];
    assert_eq!(duplicate_pin_numbers(pins), [false, false]);
}
