//! Scaling SVG path data vertically, for `vscale`: every y coordinate (and
//! every arc's y radius) is multiplied, x is kept, absolute and relative
//! commands alike. Text is never scaled, so labels stay upright.

use crate::path_data::{scaled, tokens};

/// `d` with its y values multiplied by `factor`; `d` itself when the
/// factor is 1 or the data cannot be read.
pub(crate) fn scale_y(d: &str, factor: f64) -> String {
    if (factor - 1.0).abs() < f64::EPSILON {
        return d.to_string();
    }
    match tokens(d) {
        Some(tokens) => scaled(&tokens, 1.0, factor),
        None => d.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaling_by_one_keeps_the_text() {
        assert_eq!(scale_y("m0,20 20,0", 1.0), "m0,20 20,0");
    }

    #[test]
    fn y_values_are_scaled_and_x_kept() {
        assert_eq!(scale_y("m0,20 3,-10", 2.0), "m 0,40,3,-20");
        assert_eq!(
            scale_y("M0,20 C 10,10 15,10 20,10 z", 0.5),
            "M 0,10 C 10,5,15,5,20,5 z"
        );
        assert_eq!(scale_y("v 4 h 3", 2.0), "v 8 h 3");
    }

    #[test]
    fn arcs_scale_the_y_radius_and_end() {
        assert_eq!(scale_y("a 4 4 0 0 0 -4 4", 2.0), "a 4,8,0,0,0,-4,8");
    }
}
