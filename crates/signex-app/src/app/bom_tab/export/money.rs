//! Money across the `.snxbom` boundary. The tab holds a price as an `f64`
//! of the currency unit; the file holds whole millionths of it
//! (`unit_price_micros`), so a price reads back exactly.
//!
//! The conversion is the product with a million, rounded half to even
//! (`1.5` and `2.5` both become 2). A price that is negative, not a number
//! or too big for 64 bits has no representation and gives `None`; the
//! caller leaves the offer out and does not write a wrong price.

/// Millionths in one currency unit.
const MICROS_PER_UNIT: f64 = 1_000_000.0;

/// 2^64: the first value a `u64` cannot hold.
const TWO_POW_64: f64 = 18_446_744_073_709_551_616.0;

/// `price` of a currency unit as whole millionths, half to even.
pub(super) fn unit_price_micros(price: f64) -> Option<u64> {
    micros_of_scaled(price * MICROS_PER_UNIT)
}

/// `scaled` (already in millionths) rounded half to even.
pub(super) fn micros_of_scaled(scaled: f64) -> Option<u64> {
    if !scaled.is_finite() || scaled < 0.0 {
        return None;
    }
    let rounded = scaled.round_ties_even();
    // `rounded` is whole and at least 0: it fits when it is below 2^64.
    (rounded < TWO_POW_64).then_some(rounded as u64)
}

/// The price in currency units that `micros` stands for.
pub(super) fn price_of_micros(micros: u64) -> f64 {
    micros as f64 / MICROS_PER_UNIT
}
