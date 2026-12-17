//! #3760: the on-segment test holds at the ends of the key range.
use super::*;

const MIN: i64 = i64::MIN;
const MAX: i64 = i64::MAX;

#[test]
fn a_point_on_a_segment_spanning_the_whole_range_is_on_it() {
    assert!(point_on_segment((0, 0), (MIN, 0), (MAX, 0)));
    assert!(point_on_segment((7, MAX), (7, MIN), (7, MAX)));
    assert!(!point_on_segment((0, 1), (MIN, 0), (MAX, 0)));
}

#[test]
fn a_diagonal_across_the_whole_range_is_judged_exactly() {
    assert!(point_on_segment((MAX, MAX), (MIN, MIN), (MAX, MAX)));
    assert!(point_on_segment((0, 0), (-5, -5), (MAX, MAX)));
    assert!(!point_on_segment((MAX, MAX - 1), (MIN, MIN), (MAX, MAX)));
    assert!(!point_on_segment((MIN + 1, MIN), (MIN, MIN), (MAX, MAX)));
}
