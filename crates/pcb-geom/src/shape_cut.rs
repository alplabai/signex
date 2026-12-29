//! A shape cut into its convex pieces once, for a caller that measures the
//! same shape against many others: cutting a large filled polygon is the
//! dear part of [`Shape::overlaps`] and [`Shape::separation`].

use crate::shape::Shape;
use crate::shape_gap::{Separation, cores_separation};
use crate::shape_overlap::{Core, any_cores_overlap};

/// A [`Shape`] with its convex pieces kept.
pub struct CutShape {
    cores: Vec<Core>,
}

impl CutShape {
    /// Cut `shape` into its convex pieces.
    pub fn new(shape: &Shape) -> Self {
        Self {
            cores: shape.cores(),
        }
    }

    /// [`Shape::overlaps`] of the two cut shapes.
    pub fn overlaps(&self, other: &CutShape) -> bool {
        any_cores_overlap(&self.cores, &other.cores)
    }

    /// [`Shape::separation`] of the two cut shapes.
    pub fn separation(&self, other: &CutShape) -> Separation {
        cores_separation(&self.cores, &other.cores)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::PointNm;

    #[test]
    fn a_cut_shape_measures_as_the_shape_does() {
        let p = PointNm::new;
        let ring = vec![
            p(0, 0),
            p(4_000, 0),
            p(4_000, 4_000),
            p(2_000, 1_000),
            p(0, 4_000),
        ];
        let notch = Shape::Polygon {
            ring: crate::ccw_ring(ring),
            radius: 0,
        };
        let disc = Shape::Disc {
            center: p(2_000, 3_000),
            radius: 500,
        };
        let (a, b) = (CutShape::new(&notch), CutShape::new(&disc));
        assert_eq!(a.overlaps(&b), notch.overlaps(&disc));
        assert_eq!(a.separation(&b), notch.separation(&disc));
    }
}
