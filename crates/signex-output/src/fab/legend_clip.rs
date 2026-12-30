//! The legend clip (#4426), a Gerber setting off by default: each legend
//! image is cut at its side's solder mask openings by drawing the mask
//! image's own marks after the legend in clear polarity, as plain legend
//! graphics (`gerber::write_image`). See `docs/OUTPUT_JOBS.md`, "Gerber
//! settings".

use pcb_geom::{PointNm, Polygon, hole_free_pieces};

use super::collect::Images;
use super::layers::FabLayer;
use super::marks::{Attributes, Function, Mark};

/// What cuts the image on `layer`: the marks of its side's solder mask
/// image when `layer` is a legend that draws something, else nothing.
pub(crate) fn cuts(images: &Images, layer: FabLayer) -> Vec<Mark> {
    let FabLayer::Legend(face) = layer else {
        return Vec::new();
    };
    if images.get(&layer).is_none_or(Vec::is_empty) {
        return Vec::new();
    }
    images
        .get(&FabLayer::Mask(face))
        .map_or_else(Vec::new, |mask| mask.iter().flat_map(cut_of).collect())
}

/// `mark` as cuts with no hole, and as plain legend graphics: no object
/// attributes and no pad function, which are the mask image's, not the
/// legend's. A mask region's hole is mask that stays, so the region is cut
/// into pieces around it and the legend there stays.
fn cut_of(mark: &Mark) -> Vec<Mark> {
    let attributes = Attributes::default();
    match mark {
        Mark::Region { outline, holes, .. } if !holes.is_empty() => {
            let whole = Polygon::new(outline.clone(), holes.clone());
            let pieces = hole_free_pieces(&[whole]).into_iter().map(|p| p.outer);
            outlines_or_whole(pieces.collect(), outline)
                .into_iter()
                .map(|outline| Mark::Region {
                    outline,
                    holes: Vec::new(),
                    attributes: attributes.clone(),
                })
                .collect()
        }
        Mark::Region { outline, .. } => vec![Mark::Region {
            outline: outline.clone(),
            holes: Vec::new(),
            attributes,
        }],
        Mark::Flash { shape, at, .. } => vec![Mark::Flash {
            shape: shape.clone(),
            function: Function::Graphic,
            at: *at,
            attributes,
        }],
        Mark::Stroke {
            width,
            start,
            steps,
            ..
        } => vec![Mark::Stroke {
            width: *width,
            function: Function::Graphic,
            start: *start,
            steps: steps.clone(),
            attributes,
        }],
    }
}

/// The pieces of a mask region with holes, or its whole outline when the
/// split gives none (a degenerate or self-touching region): the opening is
/// then cut whole, island included, rather than not at all.
fn outlines_or_whole(pieces: Vec<Vec<PointNm>>, outline: &[PointNm]) -> Vec<Vec<PointNm>> {
    if pieces.is_empty() {
        vec![outline.to_vec()]
    } else {
        pieces
    }
}

#[cfg(test)]
mod tests {
    use super::super::layers::Face;
    use super::super::marks::{ApertureShape, Step};
    use super::*;

    fn square(from: i64, to: i64) -> Vec<PointNm> {
        vec![
            PointNm::new(from, from),
            PointNm::new(to, from),
            PointNm::new(to, to),
            PointNm::new(from, to),
        ]
    }

    fn line() -> Mark {
        Mark::Stroke {
            width: 100_000,
            function: Function::Graphic,
            start: PointNm::new(0, 5_000_000),
            steps: vec![Step::Line(PointNm::new(10_000_000, 5_000_000))],
            attributes: Attributes::default(),
        }
    }

    /// A mask opening with an island of mask left in it: the cuts have no
    /// hole and leave the island out, and only a drawn legend is cut.
    #[test]
    fn a_mask_region_with_a_hole_cuts_around_the_island() {
        let opening = Mark::Region {
            outline: square(0, 10_000_000),
            holes: vec![square(4_000_000, 6_000_000)],
            attributes: Attributes::default(),
        };
        let mut images = Images::new();
        images.insert(FabLayer::Mask(Face::Top), vec![opening]);
        images.insert(FabLayer::Legend(Face::Top), vec![line()]);
        let pieces = cuts(&images, FabLayer::Legend(Face::Top));
        assert!(pieces.len() >= 2, "{pieces:?}");
        let area: i128 = (pieces.iter())
            .map(|cut| match cut {
                Mark::Region { outline, holes, .. } => {
                    assert!(holes.is_empty(), "{cut:?}");
                    pcb_geom::twice_signed_area(outline).abs()
                }
                other => panic!("a region is cut as regions: {other:?}"),
            })
            .sum();
        let (whole, island) = (10_000_000_i128.pow(2), 2_000_000_i128.pow(2));
        assert_eq!(area, 2 * (whole - island));

        assert!(cuts(&images, FabLayer::Legend(Face::Bottom)).is_empty());
        assert!(cuts(&images, FabLayer::Mask(Face::Top)).is_empty());
        images.insert(FabLayer::Legend(Face::Top), Vec::new());
        assert!(cuts(&images, FabLayer::Legend(Face::Top)).is_empty());
    }

    /// A split that gives no piece cuts the opening whole, and a degenerate
    /// region with a hole still gives a cut with no hole.
    #[test]
    fn a_region_the_split_cannot_cut_is_cut_whole() {
        let outline = square(0, 10_000_000);
        assert_eq!(
            outlines_or_whole(Vec::new(), &outline),
            std::slice::from_ref(&outline)
        );
        let pieces = vec![square(0, 1), square(2, 3)];
        assert_eq!(outlines_or_whole(pieces.clone(), &outline), pieces);

        let flat =
            |y: i64| -> Vec<PointNm> { (0..3).map(|i| PointNm::new(i * 5_000_000, y)).collect() };
        let degenerate = Mark::Region {
            outline: flat(0),
            holes: vec![flat(0)],
            attributes: Attributes::default(),
        };
        let cut = cut_of(&degenerate);
        assert!(!cut.is_empty(), "the opening is cut, not dropped");
        assert!(
            cut.iter()
                .all(|m| matches!(m, Mark::Region { holes, .. } if holes.is_empty()))
        );
    }

    /// The cuts carry no net, pin or pad, and a pad opening is drawn as a
    /// legend graphic: the legend file names no mask object.
    #[test]
    fn the_cuts_carry_no_mask_attributes() {
        let attributes = Attributes {
            net: Some("GND".to_string()),
            pin: Some(("U1".to_string(), "1".to_string())),
            pad: Some((0, 0)),
            depth: None,
        };
        let pad = Mark::Flash {
            shape: ApertureShape::Circle {
                diameter: 1_600_000,
            },
            function: Function::PadOpening,
            at: PointNm::new(1, 2),
            attributes: attributes.clone(),
        };
        let region = Mark::Region {
            outline: square(0, 10),
            holes: Vec::new(),
            attributes,
        };
        let cuts: Vec<Mark> = [pad, region].iter().flat_map(cut_of).collect();
        assert_eq!(cuts.len(), 2);
        match &cuts[0] {
            Mark::Flash {
                function,
                at,
                attributes,
                ..
            } => {
                assert_eq!(*function, Function::Graphic);
                assert_eq!(*at, PointNm::new(1, 2));
                assert_eq!(*attributes, Attributes::default());
            }
            other => panic!("a flash stays a flash: {other:?}"),
        }
        assert!(
            matches!(&cuts[1], Mark::Region { attributes, .. } if *attributes == Attributes::default())
        );
    }
}
