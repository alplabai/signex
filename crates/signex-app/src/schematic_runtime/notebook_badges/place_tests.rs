//! #3210: a row of flags moves off parts, pins, labels and other rows to
//! the first free corner of its part or label, and stays there at any
//! zoom; the flags of a row never overlap (Caner, 2026-12-02).

use signex_types::schematic::{
    FillType, Graphic, LabelType, LibGraphic, LibPin, LibSymbol, Pin, PinDirection, PinShapeStyle,
};

use super::place::{
    BadgeCorner, Target, badge_box, choose_corners, foot_at, placement_scale, row_feet, row_metrics,
};
use super::*;

fn aabb(x0: f64, y0: f64, x1: f64, y1: f64) -> Aabb {
    Aabb::new(x0, y0, x1, y1)
}

#[test]
fn a_row_takes_the_first_free_corner_and_never_lands_on_an_earlier_row() {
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
    // A carries two kinds, one with two blocks; B one kind.
    let targets = [
        Target {
            bbox: a,
            own: Some(0),
            counts: vec![2, 1],
        },
        Target {
            bbox: b,
            own: Some(1),
            counts: vec![1],
        },
    ];
    let corners = choose_corners(&targets, &obstacles, scale);
    assert_eq!(
        corners,
        [BadgeCorner::BottomRight, BadgeCorner::TopLeft],
        "A's top corners are covered; B's top-right is on A's row"
    );
    let rows: Vec<Aabb> = (corners.iter().zip(&targets))
        .map(|(&c, t)| {
            let m = row_metrics(scale, &t.counts);
            badge_box(foot_at(c, &t.bbox, &m), &m)
        })
        .collect();
    assert!(!rows[0].overlaps_interior(&rows[1]));
    // A's two flags stand inside its row's box, apart.
    let row = row_metrics(scale, &targets[0].counts);
    let first = foot_at(corners[0], &a, &row);
    let flags: Vec<Aabb> = (row_feet(first, &targets[0].counts, scale).into_iter())
        .zip(&targets[0].counts)
        .map(|(foot, &count)| badge_box(foot, &badge_metrics(scale, count)))
        .collect();
    assert_eq!(flags.len(), 2);
    assert!(
        !flags[0].overlaps_interior(&flags[1]),
        "the flags do not overlap"
    );
    for flag in &flags {
        assert!(flag.min_x >= rows[0].min_x - 1e-4 && flag.max_x <= rows[0].max_x + 1e-4);
    }
}

#[test]
fn with_no_free_corner_the_row_stays_at_the_top_right() {
    let a = aabb(0.0, 0.0, 10.0, 4.0);
    let everywhere = aabb(-100.0, -100.0, 100.0, 100.0);
    let targets = [Target {
        bbox: a,
        own: None,
        counts: vec![1, 1, 3],
    }];
    assert_eq!(
        choose_corners(&targets, &[everywhere], 4.0),
        [BadgeCorner::TopRight]
    );
}

/// A row reaching over a neighbour flush with its part's top (or bottom)
/// edge stands above (or below) it and covers nothing, so that corner is
/// free (#3398: a two-flag row reaches past the next part of a line).
#[test]
fn a_neighbour_flush_with_the_parts_edge_leaves_the_corner_free() {
    let a = aabb(0.0, -2.8, 8.0, 2.8);
    let flush = aabb(12.0, -2.8, 20.0, 2.8);
    let targets = [Target {
        bbox: a,
        own: Some(0),
        counts: vec![3, 1],
    }];
    assert_eq!(
        choose_corners(&targets, &[a, flush], 4.0),
        [BadgeCorner::TopRight],
        "the row stands above the flush neighbour"
    );
    let above = aabb(-40.0, -20.0, 40.0, -3.0);
    assert_eq!(
        choose_corners(&targets, &[a, flush, above], 4.0),
        [BadgeCorner::BottomRight],
        "with both top corners covered, below the flush neighbour"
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

fn flag(kind: AnnotationKind, tone: BadgeTone, count: u32) -> BadgeMark {
    BadgeMark { kind, tone, count }
}

/// U3 carries a row of two flags, C1 and the VBUS label one each.
fn dense_badges() -> NotebookBadges {
    let mut badges = NotebookBadges::default();
    badges.parts.insert(
        "U3".into(),
        vec![
            flag(AnnotationKind::Issue, BadgeTone::OpenIssue, 2),
            flag(AnnotationKind::Decision, BadgeTone::Notes, 1),
        ],
    );
    badges.parts.insert(
        "C1".into(),
        vec![flag(AnnotationKind::Note, BadgeTone::Notes, 2)],
    );
    badges.nets.insert(
        "VBUS".into(),
        vec![flag(AnnotationKind::Measurement, BadgeTone::Pass, 1)],
    );
    badges
}

#[test]
fn flags_cover_no_part_pin_label_or_flag_at_fit_zoom_and_zoomed_in() {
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
        assert_eq!(placed.len(), 4, "U3's two flags, C1's and the VBUS label's");
        let boxes: Vec<Aabb> = (placed.iter())
            .map(|b| badge_box(b.foot, &badge_metrics(scale, b.mark.count)))
            .collect();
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
                    "two flags overlap at {scale} px/mm"
                );
            }
        }
        let u3 = &placed[0];
        assert_ne!(
            u3.foot,
            [parts[0].max_x as f32, parts[0].min_y as f32],
            "U3's row left the covered corner"
        );
        assert_eq!(placed[1].target, u3.target, "U3's second flag");
        assert_eq!(placed[1].corner, u3.corner, "in the same row");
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
