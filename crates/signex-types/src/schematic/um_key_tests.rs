//! The µm "same point" key rounds straight from mm (#4028): never through
//! the file's nanometre conversion, which rounds twice.

use super::Point;

fn key_x(x: f64) -> i64 {
    Point::new(x, 0.0).um_key().0
}

/// The half-step boundaries, positive and negative.
#[test]
fn the_um_key_rounds_half_steps_away_from_zero() {
    assert_eq!(key_x(0.0004996), 0);
    assert_eq!(key_x(-0.0004996), 0);
    assert_eq!(key_x(0.0005), 1);
    assert_eq!(key_x(-0.0005), -1);
    assert_eq!(Point::new(0.0005, -0.0004996).um_key(), (1, 0));
}

/// Through nm, 0.0004996 mm is 500 nm and rounds up to 1 µm; read straight
/// from mm it is 0 µm. The key must be the direct one.
#[test]
fn the_um_key_is_not_derived_from_the_stored_nanometres() {
    let x = 0.0004996;
    let nm = crate::format::mm_as_stored_nm(x).expect("storable");
    let through_nm = (nm as f64 / 1000.0).round() as i64;
    assert_eq!(through_nm, 1);
    assert_eq!(key_x(x), 0);
    assert_ne!(key_x(x), through_nm);
}
