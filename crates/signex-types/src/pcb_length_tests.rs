//! #2797: the length-matching group's band test and topology words.

use super::*;

fn group() -> LengthGroup {
    LengthGroup {
        uuid: Uuid::from_u128(1),
        name: "DDR_DQ".into(),
        target_mm: 28.5,
        tolerance_mm: 0.25,
        topology: LengthTopology::Chain,
        members: vec!["DDR_DQ0".into(), "DDR_DQ6".into()],
        skew_mm: None,
    }
}

/// #4365: a spread equal to the skew passes, compared in whole nm; a group
/// with no skew is never over it.
#[test]
fn a_spread_on_the_skew_passes() {
    let mut g = group();
    assert!(!g.is_over_skew(10.0), "no skew set");
    g.skew_mm = Some(0.25);
    assert!(!g.is_over_skew(0.25));
    assert!(!g.is_over_skew(10.25 - 10.0));
    assert!(g.is_over_skew(0.250_001));
    assert!(g.is_over_skew(0.343));
    assert!(g.is_over_skew(f64::NAN));
    assert!(!is_over_skew(0.0, -1.0), "a negative skew counts as zero");
    assert!(is_over_skew(0.000_001, -1.0));
}

#[test]
fn a_length_on_the_band_edge_is_in_the_band() {
    let g = group();
    assert!(!g.is_out_of_band(28.75));
    assert!(!g.is_out_of_band(28.25));
    assert!(g.is_out_of_band(28.751));
    assert!(g.is_out_of_band(28.91));
    assert!(g.is_out_of_band(f64::NAN));
}

#[test]
fn a_negative_tolerance_counts_as_zero() {
    assert!(!is_out_of_band(10.0, 10.0, -1.0));
    assert!(is_out_of_band(10.001, 10.0, -1.0));
}

#[test]
fn topology_words_round_trip() {
    for topology in LengthTopology::ALL {
        assert_eq!(LengthTopology::from_token(topology.token()), Some(topology));
    }
    assert_eq!(LengthTopology::from_token("ring"), None);
    assert_eq!(LengthTopology::FlyBy.token(), "fly_by");
}

#[test]
fn the_rule_name_follows_the_group() {
    let g = group();
    assert_eq!(g.rule_name(), "MatchedLengths_DDR_DQ");
    assert!(g.has_member("DDR_DQ6"));
    assert!(!g.has_member("DDR_DQ7"));
}
