//! What a compared object is and how big, for a difference's detail
//! ("Track 0.250 wide, 4.700 long"), and the board pins a track runs
//! between ("U1 pin 5 → R1 pin 1"). Mockup row 193d.

use pcb_geom::{PointNm, RectNm, Shape};

use crate::{Object, ObjectKind};

/// What an object is, and its size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Figure {
    /// A drawn line or arc: its width (`None` when the aperture is not
    /// round) and its length along its path.
    Track {
        width_nm: Option<i64>,
        length_nm: i64,
    },
    /// A flashed pad: the box of its shape.
    Pad { width_nm: i64, height_nm: i64 },
    /// A region (a plane or a pour): the box of its outline.
    Region { width_nm: i64, height_nm: i64 },
    /// A drill hit or slot: its size, where the file gives one.
    Hole { diameter_nm: Option<i64> },
}

impl Figure {
    /// The figure of `object`.
    pub fn of(object: &Object) -> Self {
        let (width_nm, height_nm) = box_size(&object.shapes);
        match object.kind {
            ObjectKind::Flash { .. } => Figure::Pad {
                width_nm,
                height_nm,
            },
            ObjectKind::Region { .. } => Figure::Region {
                width_nm,
                height_nm,
            },
            ObjectKind::Hole { diameter, .. } => Figure::Hole {
                diameter_nm: diameter,
            },
            ObjectKind::Line { from, to } => Figure::Track {
                width_nm: track_width(&object.shapes),
                length_nm: length(from, to),
            },
            ObjectKind::Arc { from, to, .. } => Figure::Track {
                width_nm: track_width(&object.shapes),
                length_nm: along(&object.shapes).unwrap_or_else(|| length(from, to)),
            },
        }
    }
}

/// The two ends of a track or arc; `None` for any other object.
pub(super) fn track_ends(kind: &ObjectKind) -> Option<(PointNm, PointNm)> {
    match *kind {
        ObjectKind::Line { from, to } | ObjectKind::Arc { from, to, .. } => Some((from, to)),
        _ => None,
    }
}

fn box_size(shapes: &[Shape]) -> (i64, i64) {
    shapes
        .iter()
        .map(Shape::aabb)
        .reduce(|a, b| a.union(&b))
        .map_or((0, 0), |r: RectNm| (r.width(), r.height()))
}

/// A round aperture draws capsules as wide as its diameter.
fn track_width(shapes: &[Shape]) -> Option<i64> {
    shapes.iter().find_map(|shape| match *shape {
        Shape::Capsule { radius, .. } => Some(radius * 2),
        _ => None,
    })
}

/// The length along an arc drawn as capsules; `None` when any piece is not
/// a capsule.
fn along(shapes: &[Shape]) -> Option<i64> {
    if shapes.is_empty() {
        return None;
    }
    shapes.iter().try_fold(0_i64, |sum, shape| match *shape {
        Shape::Capsule { a, b, .. } => Some(sum + length(a, b)),
        _ => None,
    })
}

fn length(a: PointNm, b: PointNm) -> i64 {
    (a.distance_sq(b) as f64).sqrt().round() as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ObjectAttributes, Polarity, SourceLine};

    fn object(kind: ObjectKind, shapes: Vec<Shape>) -> Object {
        Object {
            kind,
            polarity: Polarity::Dark,
            aperture: Some(10),
            attributes: ObjectAttributes::default(),
            at: SourceLine {
                file: "t-L1.gbr".to_string(),
                line: 1,
            },
            shapes,
        }
    }

    #[test]
    fn a_track_reads_its_width_and_length() {
        let (a, b) = (PointNm::new(0, 0), PointNm::new(4_700_000, 0));
        let track = object(
            ObjectKind::Line { from: a, to: b },
            vec![Shape::Capsule {
                a,
                b,
                radius: 125_000,
            }],
        );
        assert_eq!(
            Figure::of(&track),
            Figure::Track {
                width_nm: Some(250_000),
                length_nm: 4_700_000
            }
        );
        assert_eq!(track_ends(&track.kind), Some((a, b)));
    }

    #[test]
    fn a_pad_reads_the_box_of_its_shape() {
        let at = PointNm::new(0, 0);
        let pad = object(
            ObjectKind::Flash { at },
            vec![Shape::Rect {
                center: at,
                half_w: 500_000,
                half_h: 250_000,
                rotation_deg: 0.0,
            }],
        );
        assert_eq!(
            Figure::of(&pad),
            Figure::Pad {
                width_nm: 1_000_000,
                height_nm: 500_000
            }
        );
        assert_eq!(track_ends(&pad.kind), None);
    }
}
