//! The legend clip (#4426), a Gerber setting off by default: each legend
//! image is cut at its side's solder mask openings by drawing the mask
//! image's own marks after the legend in clear polarity, as plain legend
//! graphics (`gerber::write_image`), each grown by the clearance. See
//! `docs/OUTPUT_JOBS.md`, "Gerber settings".

use pcb_geom::{PointNm, Polygon, drawn_or_normalised, hole_free_pieces, offset};

use super::collect::Images;
use super::layers::FabLayer;
use super::marks::{ApertureShape, Attributes, Function, Mark};

/// What cuts the image on `layer`: the marks of its side's solder mask
/// image, each grown by `clearance` nm, when `layer` is a legend that draws
/// something, else nothing.
pub(crate) fn cuts(images: &Images, layer: FabLayer, clearance: i64) -> Vec<Mark> {
    let FabLayer::Legend(face) = layer else {
        return Vec::new();
    };
    if images.get(&layer).is_none_or(Vec::is_empty) {
        return Vec::new();
    }
    images
        .get(&FabLayer::Mask(face))
        .map_or_else(Vec::new, |mask| {
            (mask.iter())
                .flat_map(|mark| grown(mark, clearance))
                .flat_map(|mark| cut_of(&mark))
                .collect()
        })
}

/// `mark` grown by `by` nm on every side, as the cut around an opening
/// with that clearance: a flash's shape or a stroke's pen `2 * by` wider
/// with its corners rounded by `by`, a region offset outward (the mask
/// kept in its holes shrinks). Unchanged at 0.
fn grown(mark: &Mark, by: i64) -> Vec<Mark> {
    if by <= 0 {
        return vec![mark.clone()];
    }
    match mark {
        Mark::Flash {
            shape: ApertureShape::Outline { corners },
            at,
            attributes,
            ..
        } => {
            let ring = corners.iter().map(|c| PointNm::new(c.x + at.x, c.y + at.y));
            grown_region(ring.collect(), Vec::new(), by, attributes)
        }
        Mark::Flash {
            shape,
            function,
            at,
            attributes,
        } => vec![Mark::Flash {
            shape: grown_shape(shape, by),
            function: *function,
            at: *at,
            attributes: attributes.clone(),
        }],
        Mark::Stroke {
            width,
            function,
            start,
            steps,
            attributes,
        } => vec![Mark::Stroke {
            width: width + 2 * by,
            function: *function,
            start: *start,
            steps: steps.clone(),
            attributes: attributes.clone(),
        }],
        Mark::Region {
            outline,
            holes,
            attributes,
        } => grown_region(outline.clone(), holes.clone(), by, attributes),
    }
}

/// A flash shape grown by `by` on every side: a rectangle becomes a
/// rectangle with corners of radius `by`. A polygon is grown as a region.
fn grown_shape(shape: &ApertureShape, by: i64) -> ApertureShape {
    let wider = |w: i64, h: i64| (w + 2 * by, h + 2 * by);
    match *shape {
        ApertureShape::Circle { diameter } => ApertureShape::Circle {
            diameter: diameter + 2 * by,
        },
        ApertureShape::Rect { w, h } => {
            let (w, h) = wider(w, h);
            ApertureShape::RoundRect {
                w,
                h,
                r: by,
                udeg: 0,
            }
        }
        ApertureShape::TurnedRect { w, h, udeg } => {
            let (w, h) = wider(w, h);
            ApertureShape::RoundRect { w, h, r: by, udeg }
        }
        ApertureShape::Obround { w, h } => {
            let (w, h) = wider(w, h);
            ApertureShape::Obround { w, h }
        }
        ApertureShape::TurnedObround { w, h, udeg } => {
            let (w, h) = wider(w, h);
            ApertureShape::TurnedObround { w, h, udeg }
        }
        ApertureShape::RoundRect { w, h, r, udeg } => {
            let (w, h) = wider(w, h);
            ApertureShape::RoundRect {
                w,
                h,
                r: r + by,
                udeg,
            }
        }
        ApertureShape::Outline { ref corners } => ApertureShape::Outline {
            corners: corners.clone(),
        },
    }
}

/// The region `outline` less `holes`, offset outward by `by`. When the
/// offset gives nothing (a degenerate outline) the region is cut as it is.
fn grown_region(
    outline: Vec<PointNm>,
    holes: Vec<Vec<PointNm>>,
    by: i64,
    attributes: &Attributes,
) -> Vec<Mark> {
    let whole = Polygon::new(outline, holes);
    // Read as the Gerber writer and the design rule check read a drawn
    // outline first: offset alone can lose a self-crossing outline's
    // smaller lobe.
    let areas = drawn_or_normalised(whole.clone());
    let pieces = offset(&areas, by);
    let pieces = if pieces.is_empty() {
        vec![whole]
    } else {
        pieces
    };
    (pieces.into_iter())
        .map(|piece| Mark::Region {
            outline: piece.outer,
            holes: piece.holes,
            attributes: attributes.clone(),
        })
        .collect()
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
        let pieces = cuts(&images, FabLayer::Legend(Face::Top), 0);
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

        assert!(cuts(&images, FabLayer::Legend(Face::Bottom), 0).is_empty());
        assert!(cuts(&images, FabLayer::Mask(Face::Top), 0).is_empty());
        images.insert(FabLayer::Legend(Face::Top), Vec::new());
        assert!(cuts(&images, FabLayer::Legend(Face::Top), 0).is_empty());
    }

    /// #4426: the clearance grows every kind of cut by its width on each
    /// side; 0 leaves the cut as the opening.
    #[test]
    fn the_clearance_grows_each_cut() {
        let by = 100_000;
        let flash = |shape| Mark::Flash {
            shape,
            function: Function::PadOpening,
            at: PointNm::new(0, 0),
            attributes: Attributes::default(),
        };
        let shape_of = |mark: &Mark| match mark {
            Mark::Flash { shape, .. } => shape.clone(),
            other => panic!("a flash stays a flash: {other:?}"),
        };
        let circle = flash(ApertureShape::Circle {
            diameter: 1_000_000,
        });
        assert_eq!(grown(&circle, 0), vec![circle.clone()]);
        assert_eq!(
            shape_of(&grown(&circle, by)[0]),
            ApertureShape::Circle {
                diameter: 1_200_000
            }
        );
        let rect = flash(ApertureShape::Rect {
            w: 1_000_000,
            h: 500_000,
        });
        assert_eq!(
            shape_of(&grown(&rect, by)[0]),
            ApertureShape::RoundRect {
                w: 1_200_000,
                h: 700_000,
                r: by,
                udeg: 0
            },
            "a grown rectangle has round corners"
        );
        let round = flash(ApertureShape::RoundRect {
            w: 1_000_000,
            h: 500_000,
            r: 50_000,
            udeg: 45_000_000,
        });
        assert_eq!(
            shape_of(&grown(&round, by)[0]),
            ApertureShape::RoundRect {
                w: 1_200_000,
                h: 700_000,
                r: 150_000,
                udeg: 45_000_000
            }
        );
        match &grown(&line(), by)[0] {
            Mark::Stroke { width, .. } => assert_eq!(*width, 300_000),
            other => panic!("a stroke stays a stroke: {other:?}"),
        }

        let area = |marks: &[Mark]| -> i128 {
            (marks.iter())
                .map(|m| match m {
                    Mark::Region { outline, .. } => pcb_geom::twice_signed_area(outline).abs() / 2,
                    other => panic!("a region: {other:?}"),
                })
                .sum()
        };
        let region = Mark::Region {
            outline: square(0, 1_000_000),
            holes: Vec::new(),
            attributes: Attributes::default(),
        };
        let wider = area(&grown(&region, by));
        // The square plus its four sides' strips plus the rounded corners.
        let want = 1_000_000_i128.pow(2) + 4 * 1_000_000 * 100_000 + 31_415_926_535;
        assert!((wider - want).abs() < want / 1_000, "{wider} vs {want}");
        let polygon = flash(ApertureShape::Outline {
            corners: square(-500_000, 500_000),
        });
        let grown_polygon = grown(&polygon, by);
        assert!(matches!(grown_polygon[0], Mark::Region { .. }));
        assert!((area(&grown_polygon) - want).abs() < want / 1_000);
    }

    /// #4426: the mask under a legend line, cut with a clearance, takes
    /// away more of the line than the opening alone.
    #[test]
    fn a_cut_with_a_clearance_reaches_past_the_opening() {
        let opening = Mark::Flash {
            shape: ApertureShape::Circle {
                diameter: 1_000_000,
            },
            function: Function::PadOpening,
            at: PointNm::new(5_000_000, 5_000_000),
            attributes: Attributes::default(),
        };
        let mut images = Images::new();
        images.insert(FabLayer::Mask(Face::Top), vec![opening]);
        images.insert(FabLayer::Legend(Face::Top), vec![line()]);
        let diameter = |clearance| match &cuts(&images, FabLayer::Legend(Face::Top), clearance)[0] {
            Mark::Flash {
                shape: ApertureShape::Circle { diameter },
                ..
            } => *diameter,
            other => panic!("a circle: {other:?}"),
        };
        assert_eq!(diameter(0), 1_000_000);
        assert_eq!(diameter(250_000), 1_500_000);
    }

    /// #4432 review: a mask region whose outline crosses itself is grown
    /// from all it encloses, so the smaller lobe is cut too.
    #[test]
    fn a_self_crossing_opening_grows_both_its_lobes() {
        const M: i64 = 1_000_000;
        // Crossing at (2, 1.5) mm: a 2 mm2 lobe on the left, 18 mm2 on the
        // right, wound the other way.
        let bowtie = Mark::Region {
            outline: vec![
                PointNm::new(0, 0),
                PointNm::new(8 * M, 6 * M),
                PointNm::new(8 * M, 0),
                PointNm::new(0, 2 * M),
            ],
            holes: Vec::new(),
            attributes: Attributes::default(),
        };
        let area: i128 = (grown(&bowtie, 10_000).iter())
            .map(|m| match m {
                Mark::Region { outline, holes, .. } => {
                    let holes: i128 = holes
                        .iter()
                        .map(|h| pcb_geom::twice_signed_area(h).abs())
                        .sum();
                    (pcb_geom::twice_signed_area(outline).abs() - holes) / 2
                }
                other => panic!("a region: {other:?}"),
            })
            .sum();
        let (lobes, one) = (20 * i128::from(M).pow(2), 18 * i128::from(M).pow(2));
        assert!(area > lobes, "both lobes and their growth: {area}");
        assert!(area < lobes + one / 10, "{area}");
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
