//! Money across the `.snxbom` boundary: whole millionths, half to even.

use super::money::{micros_of_scaled, price_of_micros, unit_price_micros};

#[test]
fn a_tie_goes_to_the_even_neighbour() {
    // Exact in binary, so these are real ties.
    for (scaled, micros) in [
        (0.5, 0),
        (1.5, 2),
        (2.5, 2),
        (3.5, 4),
        (4.5, 4),
        (1_000_000.5, 1_000_000),
        (1_000_001.5, 1_000_002),
    ] {
        assert_eq!(micros_of_scaled(scaled), Some(micros), "{scaled}");
    }
}

#[test]
fn off_a_tie_it_goes_to_the_nearer_one() {
    assert_eq!(micros_of_scaled(0.4999), Some(0));
    assert_eq!(micros_of_scaled(0.5001), Some(1));
    assert_eq!(micros_of_scaled(2.5001), Some(3));
    assert_eq!(micros_of_scaled(2.4999), Some(2));
}

#[test]
fn a_price_becomes_whole_millionths() {
    assert_eq!(unit_price_micros(0.084), Some(84_000));
    assert_eq!(unit_price_micros(0.162), Some(162_000));
    assert_eq!(unit_price_micros(25.7), Some(25_700_000));
    assert_eq!(unit_price_micros(0.000_001), Some(1));
    assert_eq!(unit_price_micros(1.0), Some(1_000_000));
}

#[test]
fn a_price_finer_than_a_millionth_is_rounded_not_cut() {
    assert_eq!(unit_price_micros(0.000_000_4), Some(0));
    assert_eq!(unit_price_micros(0.000_000_6), Some(1));
    assert_eq!(unit_price_micros(0.000_001_6), Some(2));
}

#[test]
fn zero_is_a_price_and_negative_zero_too() {
    assert_eq!(unit_price_micros(0.0), Some(0));
    assert_eq!(unit_price_micros(-0.0), Some(0));
}

#[test]
fn a_price_the_file_cannot_hold_has_no_conversion() {
    for price in [-0.000_001, -1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(unit_price_micros(price), None, "{price}");
    }
}

#[test]
fn the_largest_whole_millionths_that_fit_a_u64_are_the_edge() {
    // 2^64 - 2048 is the largest f64 below 2^64.
    let largest = 18_446_744_073_709_549_568.0_f64;
    assert_eq!(micros_of_scaled(largest), Some(18_446_744_073_709_549_568));
    assert_eq!(micros_of_scaled(largest * 2.0), None);
    assert_eq!(unit_price_micros(1e300), None);
}

#[test]
fn whole_millionths_read_back_as_the_price_they_were() {
    for micros in [0, 1, 999_999, 1_000_000, 1_234_567, 25_700_000] {
        let price = price_of_micros(micros);
        assert_eq!(unit_price_micros(price), Some(micros), "{micros}");
    }
    assert_eq!(price_of_micros(84_000), 0.084);
}
