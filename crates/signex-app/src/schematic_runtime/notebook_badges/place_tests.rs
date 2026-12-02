//! #3210: a badge moves off parts, pins, labels and other badges to the
//! first free corner of its part or label, and stays there at any zoom.

use signex_types::schematic::{
    FillType, Graphic, LabelType, LibGraphic, LibPin, LibSymbol, Pin, PinDirection, PinShapeStyle,
};

use super::place::{BadgeCorner, Target, badge_box, choose_corners, foot_at, placement_scale};
use super::*;

fn aabb(x0: f64, y0: f64, x1: f64, y1: f64) -> Aabb {
    Aabb::new(x0, y0, x1, y1)
}

#[test]
fn a_badge_takes_the_first_free_corner_and_never_lands_on_an_earlier_badge() {
    let scale = 4.0;
    let a = aabb(0.0, 0.0, 10.0, 4.0);
    let b = aabb(3.0, 12.0, 9.0, 14.0);
    // Something above the right and above the left of A.
    let obstacles = [
        a,
        b,
        aabb(12.0, -5.0, 16.0, -2.0),
        aabb(-5.0, -4.0, -2.0, -1.0),
    ];
    let targets = [
        Target {
            bbox: a,
            own: Some(0),
        },
        Target {
            bbox: b,
            own: Some(1),
        },
    ];
    let corners = choose_corners(&targets, &obstacles, scale);
    assert_eq!(
        corners,
        [BadgeCorner::BottomRight, BadgeCorner::TopLeft],
        "A's top corners are covered; B's top-right is on A's badge"
    );
    let m = metrics(scale);
    let boxes: Vec<Aabb> = (corners.iter().zip(&targets))
        .map(|(&c, t)| badge_box(foot_at(c, &t.bbox, &m), &m))
        .collect();
    assert!(!boxes[0].overlaps_interior(&boxes[1]));
}

#[test]
fn with_no_free_corner_the_badge_stays_at_the_top_right() {
    let a = aabb(0.0, 0.0, 10.0, 4.0);
    let everywhere = aabb(-100.0, -100.0, 100.0, 100.0);
    let targets = [Target { bbox: a, own: None }];
    assert_eq!(
        choose_corners(&targets, &[everywhere], 4.0),
        [BadgeCorner::TopRight]
    );
}

/// A 10 x 4 mm body with one 2.54 mm pin out of its right edge.
fn part_lib() -> LibSymbol {
    let mut lib: LibSymbol =
        serde_json::from_value(serde_json::json!({ "id": "L:Part" })).expect("lib symbol");
    lib.graphics.push(LibGraphic {
        unit: 0,
        body_style: 1,
        graphic: Graphic::Rectangle {
            start: Point::new(0.0, 0.0),
            end: Point::new(10.0, 4.0),
            width: 0.0,
            fill: FillType::None,
        },
        authored_fill: None,
    });
    lib.pins.push(LibPin {
        unit: 0,
        body_style: 1,
        pin: Pin {
            direction: PinDirection::Input,
            shape_style: PinShapeStyle::Plain,
            inside_mark: None,
            position: Point::new(12.54, 2.0),
            rotation: 180.0,
            length: 2.54,
            name: "IN".into(),
            number: "1".into(),
            visible: true,
            name_visible: true,
            number_visible: true,
        },
    });
    lib
}

fn part(id: u128, reference: &str, x: f64, y: f64) -> Symbol {
    Symbol {
        uuid: uuid::Uuid::from_u128(id),
        lib_id: "L:Part".into(),
        reference: reference.into(),
        position: Point::new(x, y),
        ..Symbol::default()
    }
}

/// U3 with a part (R1, with a pin) over its top-right corner, a net label
/// over its top-left corner, and a second badged part, C1, below it.
fn dense_sheet() -> SchematicSheet {
    let lib = part_lib();
    let mut sheet = SchematicSheet {
        symbols: vec![
            part(1, "U3", 100.0, 100.0),
            part(2, "R1", 111.0, 93.0),
            part(3, "C1", 100.0, 113.0),
        ],
        labels: vec![Label::new("VBUS", Point::new(93.0, 92.0), LabelType::Net)],
        ..SchematicSheet::default()
    };
    sheet.lib_symbols.insert(lib.id.clone(), lib);
    sheet
}

fn dense_badges() -> NotebookBadges {
    let mut badges = NotebookBadges::default();
    for part in ["U3", "C1"] {
        badges.parts.insert(
            part.into(),
            BadgeMark {
                tone: BadgeTone::Notes,
                count: 2,
            },
        );
    }
    badges.nets.insert(
        "VBUS".into(),
        BadgeMark {
            tone: BadgeTone::Pass,
            count: 1,
        },
    );
    badges
}

#[test]
fn badges_cover_no_part_pin_label_or_badge_at_fit_zoom_and_zoomed_in() {
    let sheet = dense_sheet();
    let badges = dense_badges();
    let parts: Vec<Aabb> = (sheet.symbols.iter())
        .map(|s| symbol_bounds(&sheet, s))
        .collect();
    let labels: Vec<Aabb> = (sheet.labels.iter())
        .map(|l| label_aabb_with(Some(WidthSources::of(&sheet)), l, None))
        .collect();
    let fit = placement_scale(sheet.paper_mm());
    // The fixed spot is covered: R1 sits over U3's top-right corner.
    let m = metrics(fit);
    let fixed = badge_box(foot_at(BadgeCorner::TopRight, &parts[0], &m), &m);
    assert!(fixed.overlaps_interior(&parts[1]), "the fixture covers it");
    let top_left = badge_box(foot_at(BadgeCorner::TopLeft, &parts[0], &m), &m);
    assert!(
        top_left.overlaps_interior(&labels[0]),
        "and the label the next"
    );

    for scale in [fit, fit * 2.0, fit * 10.0] {
        let placed = placed_badges(&sheet, &badges, &Designators::new(), scale);
        assert_eq!(placed.len(), 3, "U3, C1 and the VBUS label");
        let m = metrics(scale);
        let boxes: Vec<Aabb> = placed.iter().map(|b| badge_box(b.foot, &m)).collect();
        for (i, (badge, area)) in placed.iter().zip(&boxes).enumerate() {
            let own = match &badge.target {
                BadgeTarget::Part(name) => sheet.symbols.iter().position(|s| &s.reference == name),
                BadgeTarget::Net(_) => None,
            };
            for (j, part) in parts.iter().enumerate() {
                if Some(j) != own {
                    assert!(
                        !area.overlaps_interior(part),
                        "{:?} covers {} at {scale} px/mm",
                        badge.target,
                        sheet.symbols[j].reference
                    );
                }
            }
            if matches!(badge.target, BadgeTarget::Part(_)) {
                assert!(
                    !labels.iter().any(|l| area.overlaps_interior(l)),
                    "{:?} covers the label at {scale} px/mm",
                    badge.target
                );
            }
            for (k, other) in boxes.iter().enumerate() {
                assert!(
                    k == i || !area.overlaps_interior(other),
                    "two badges overlap at {scale} px/mm"
                );
            }
        }
        let u3 = &placed[0];
        assert_ne!(
            u3.foot,
            [parts[0].max_x as f32, parts[0].min_y as f32],
            "U3's badge left the covered corner"
        );
    }
}

#[test]
fn the_placement_does_not_change_with_the_zoom() {
    let sheet = dense_sheet();
    let badges = dense_badges();
    let corners = |scale: f32| {
        placed_badges(&sheet, &badges, &Designators::new(), scale)
            .into_iter()
            .map(|b| b.corner)
            .collect::<Vec<_>>()
    };
    let fit = corners(placement_scale(sheet.paper_mm()));
    assert_ne!(fit[0], BadgeCorner::TopRight, "U3 moved");
    for scale in [0.5, 2.0, 8.0, 40.0] {
        assert_eq!(corners(scale), fit, "the same corners at {scale} px/mm");
    }
}
