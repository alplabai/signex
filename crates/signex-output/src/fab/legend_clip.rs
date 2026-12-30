//! The legend clip (#4426), a Gerber setting off by default: each legend
//! image is cut at its side's solder mask openings by drawing the mask
//! image's own marks after the legend in clear polarity
//! (`gerber::write_image`). See `docs/FABRICATION_OUTPUTS.md`, "Gerber".

use pcb_geom::{Polygon, hole_free_pieces};

use super::collect::Images;
use super::layers::FabLayer;
use super::marks::Mark;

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

/// `mark` as cuts with no hole. A mask region's hole is mask that stays,
/// so the region is cut into pieces around it and the legend there stays.
fn cut_of(mark: &Mark) -> Vec<Mark> {
    match mark {
        Mark::Region {
            outline,
            holes,
            attributes,
        } if !holes.is_empty() => {
            let whole = Polygon::new(outline.clone(), holes.clone());
            (hole_free_pieces(&[whole]).into_iter())
                .map(|piece| Mark::Region {
                    outline: piece.outer,
                    holes: Vec::new(),
                    attributes: attributes.clone(),
                })
                .collect()
        }
        _ => vec![mark.clone()],
    }
}

#[cfg(test)]
mod tests {
    use pcb_geom::PointNm;

    use super::super::layers::Face;
    use super::super::marks::{Attributes, Function, Step};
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
}
