//! Plane geometry of the board's profile: closed rings, their area, and
//! how far a point is from them.

use crate::error::McadError;

/// Two points closer than this (mm) are the same point.
pub(super) const SAME_POINT_MM: f64 = 1e-6;

/// The polygon as a counter-clockwise ring without repeated points.
pub(super) fn profile_ring(
    operation: &'static str,
    points: &[[f64; 2]],
) -> Result<Vec<[f64; 2]>, McadError> {
    if !points.iter().flatten().all(|c| c.is_finite()) {
        return Err(McadError::invalid(operation, "coordinates must be finite"));
    }
    let mut ring: Vec<[f64; 2]> = Vec::with_capacity(points.len());
    for &p in points {
        if ring.last().is_none_or(|&q| !same_xy(p, q)) {
            ring.push(p);
        }
    }
    while ring.len() > 1
        && ring
            .first()
            .zip(ring.last())
            .is_some_and(|(&a, &b)| same_xy(a, b))
    {
        ring.pop();
    }
    if ring.len() < 3 {
        return Err(McadError::invalid(
            operation,
            "a profile needs at least three distinct points",
        ));
    }
    let area = signed_area(&ring);
    if area.abs() <= SAME_POINT_MM * SAME_POINT_MM {
        return Err(McadError::invalid(operation, "the profile has no area"));
    }
    if area < 0.0 {
        ring.reverse();
    }
    Ok(ring)
}

pub(super) fn same_xy(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() <= SAME_POINT_MM && (a[1] - b[1]).abs() <= SAME_POINT_MM
}

/// Shoelace area, positive for a counter-clockwise ring.
pub(super) fn signed_area(ring: &[[f64; 2]]) -> f64 {
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
        .sum::<f64>()
        / 2.0
}

/// Whether `p` lies inside the closed `ring` (even-odd rule).
pub(super) fn inside_ring(ring: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut inside = false;
    for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if p[0] < x {
                inside = !inside;
            }
        }
    }
    inside
}

/// The distance from `p` to the nearest side of the closed `ring`.
pub(super) fn distance_to_ring(ring: &[[f64; 2]], p: [f64; 2]) -> f64 {
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(&a, &b)| distance_to_segment(p, a, b))
        .fold(f64::INFINITY, f64::min)
}

fn distance_to_segment(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length2 = dx * dx + dy * dy;
    let t = if length2 > 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p[0] - (a[0] + t * dx)).hypot(p[1] - (a[1] + t * dy))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clockwise_outline_with_a_closing_point_becomes_a_ccw_ring() {
        let ring = profile_ring(
            "t",
            &[[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
        )
        .expect("ring");
        assert_eq!(ring.len(), 4);
        assert!(signed_area(&ring) > 0.0);
    }

    #[test]
    fn a_degenerate_outline_is_refused() {
        assert!(profile_ring("t", &[[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]]).is_err());
        assert!(profile_ring("t", &[[0.0, 0.0], [1.0, 0.0]]).is_err());
        assert!(profile_ring("t", &[[0.0, 0.0], [f64::NAN, 0.0], [1.0, 1.0]]).is_err());
    }

    #[test]
    fn a_point_is_inside_and_this_far_from_a_square() {
        let square = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        assert!(inside_ring(&square, [5.0, 5.0]));
        assert!(!inside_ring(&square, [11.0, 5.0]));
        assert!((distance_to_ring(&square, [2.0, 5.0]) - 2.0).abs() < 1e-12);
        assert!((distance_to_ring(&square, [13.0, 14.0]) - 5.0).abs() < 1e-12);
    }
}
