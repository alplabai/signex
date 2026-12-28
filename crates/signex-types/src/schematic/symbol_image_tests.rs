//! A picture in a library symbol (#4367) turns and flips with the placed
//! part: the drawn corners under every rotation and mirror.

use super::{
    Graphic, LibGraphic, LibSymbol, Point, SchImage, SchematicSheet, Symbol, SymbolTransform,
    picture_frame, symbol_images,
};

/// A 4 x 2 mm picture whose box runs from (1, 1) to (5, 3) in library space.
fn picture() -> SchImage {
    SchImage::new(
        uuid::Uuid::from_u128(7),
        Point::new(1.0, 1.0),
        (4.0, 2.0),
        "assets/images/logo.png".into(),
        "ab".into(),
    )
}

fn at(rotation_deg: f64, mirror_x: bool, mirror_y: bool) -> SymbolTransform {
    SymbolTransform {
        origin: Point::new(100.0, 50.0),
        rotation_deg,
        mirror_x,
        mirror_y,
    }
}

fn close(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9
}

fn assert_corners(t: SymbolTransform, tl: (f64, f64), tr: (f64, f64), bl: (f64, f64)) {
    let image = picture();
    let frame = picture_frame(&image, &t);
    let want = |(x, y): (f64, f64)| Point::new(x, y);
    assert!(close(frame.top_left, want(tl)), "{t:?}: {frame:?}");
    assert!(close(frame.top_right, want(tr)), "{t:?}: {frame:?}");
    assert!(close(frame.bottom_left, want(bl)), "{t:?}: {frame:?}");
}

/// Unturned: library y up becomes world y down, so the picture's top edge is
/// the box's larger y, drawn upright.
#[test]
fn an_unturned_part_draws_the_picture_upright_at_its_box() {
    let image = picture();
    let frame = picture_frame(&image, &at(0.0, false, false));
    assert!(!frame.mirrored);
    assert_corners(
        at(0.0, false, false),
        (101.0, 47.0),
        (105.0, 47.0),
        (101.0, 49.0),
    );
    assert!(close(frame.bottom_right(), Point::new(105.0, 49.0)));
    assert!(frame.rotation_rad().abs() < 1e-12);
}

/// A part turned 90 degrees counter-clockwise turns the picture with it: its
/// top edge points up the screen.
#[test]
fn a_turned_part_turns_the_picture() {
    let t = at(90.0, false, false);
    let image = picture();
    let frame = picture_frame(&image, &t);
    assert!(!frame.mirrored);
    assert_corners(t, (97.0, 49.0), (97.0, 45.0), (99.0, 49.0));
    assert!((frame.rotation_rad() + std::f64::consts::FRAC_PI_2).abs() < 1e-9);
    for rotation in [180.0, 270.0] {
        assert!(!picture_frame(&image, &at(rotation, false, false)).mirrored);
    }
}

/// Mirrored left to right, the picture is drawn flipped: its top-left is the
/// box's right end, and it stays the right way up.
#[test]
fn a_part_mirrored_left_to_right_flips_the_picture() {
    let t = at(0.0, false, true);
    let image = picture();
    let frame = picture_frame(&image, &t);
    assert!(frame.mirrored);
    assert_corners(t, (95.0, 47.0), (99.0, 47.0), (95.0, 49.0));
    assert!(frame.rotation_rad().abs() < 1e-12);
}

/// Mirrored top to bottom, the picture is flipped and turned half a turn,
/// which is the picture upside down.
#[test]
fn a_part_mirrored_top_to_bottom_draws_the_picture_upside_down() {
    let t = at(0.0, true, false);
    let image = picture();
    let frame = picture_frame(&image, &t);
    assert!(frame.mirrored);
    assert_corners(t, (105.0, 53.0), (101.0, 53.0), (105.0, 51.0));
    assert!((frame.rotation_rad().abs() - std::f64::consts::PI).abs() < 1e-9);
}

/// Turned and mirrored, the corners follow the part's own transform: each
/// drawn corner is a corner of the transformed box, and the flip is kept.
#[test]
fn a_turned_and_mirrored_part_keeps_the_box_and_the_flip() {
    let image = picture();
    let (lo, hi) = image.bounds();
    for rotation in [0.0, 90.0, 180.0, 270.0] {
        for (mirror_x, mirror_y) in [(false, false), (true, false), (false, true), (true, true)] {
            let t = at(rotation, mirror_x, mirror_y);
            let frame = picture_frame(&image, &t);
            let boxed = [
                t.apply(Point::new(lo.x, lo.y)),
                t.apply(Point::new(hi.x, lo.y)),
                t.apply(Point::new(hi.x, hi.y)),
                t.apply(Point::new(lo.x, hi.y)),
            ];
            for corner in frame.corners() {
                assert!(
                    boxed.iter().any(|b| close(*b, corner)),
                    "{t:?}: {corner:?} not on {boxed:?}"
                );
            }
            // Both mirrors together are a half turn: no flip.
            assert_eq!(frame.mirrored, mirror_x != mirror_y, "{t:?}");
        }
    }
}

#[test]
fn rev4381_a_borderless_picture_is_a_body_for_the_not_fitted_marks() {
    use crate::schematic::{body_bounds, not_fitted_cross};

    let sym = Symbol {
        position: Point::new(100.0, 50.0),
        unit: 1,
        ..Default::default()
    };
    let body_with = |border: bool| {
        let mut lib: LibSymbol = serde_json::from_str(r#"{"id":"lib:logo"}"#).unwrap();
        lib.graphics.push(LibGraphic {
            unit: 0,
            body_style: 1,
            graphic: Graphic::Image(SchImage {
                border,
                ..picture()
            }),
            authored_fill: None,
        });
        lib
    };

    let bordered = body_with(true);
    let bounds = body_bounds(&bordered, &sym).expect("control: a bordered picture is a body");
    assert!(close(
        Point::new(bounds.min_x, bounds.min_y),
        Point::new(101.0, 47.0)
    ));
    assert!(not_fitted_cross(&bordered, &sym).is_some(), "control");

    let borderless = body_with(false);
    assert_eq!(symbol_images(&borderless, &sym).len(), 1, "control: drawn");
    assert!(
        not_fitted_cross(&borderless, &sym).is_some(),
        "a borderless picture gets no cross; bounds {:?}",
        body_bounds(&borderless, &sym)
    );
}

/// A placed part draws the pictures of its own unit only, at its transform.
#[test]
fn a_part_draws_the_pictures_of_its_unit() {
    let mut lib: LibSymbol = serde_json::from_str(r#"{"id":"lib:logo"}"#).unwrap();
    for unit in [0, 2] {
        lib.graphics.push(LibGraphic {
            unit,
            body_style: 1,
            graphic: Graphic::Image(picture()),
            authored_fill: None,
        });
    }
    assert!(lib.has_images());
    assert_eq!(lib.images().count(), 2);
    let sym = Symbol {
        position: Point::new(100.0, 50.0),
        mirror_y: true,
        unit: 1,
        ..Default::default()
    };
    let drawn = symbol_images(&lib, &sym);
    assert_eq!(drawn.len(), 1, "unit 0 is shared, unit 2 is not shown");
    assert!(drawn[0].mirrored);
    assert!(close(drawn[0].top_left, Point::new(95.0, 47.0)));
}

/// The sheet lists the pictures of the parts whose body it holds; a part
/// with no body there, or a body with no picture, draws none.
#[test]
fn a_sheet_lists_the_pictures_of_its_placed_parts() {
    let mut lib: LibSymbol = serde_json::from_str(r#"{"id":"lib:logo"}"#).unwrap();
    lib.graphics.push(LibGraphic {
        unit: 0,
        body_style: 1,
        graphic: Graphic::Image(picture()),
        authored_fill: None,
    });
    let plain: LibSymbol = serde_json::from_str(r#"{"id":"lib:plain"}"#).unwrap();
    let mut sheet = SchematicSheet::default();
    assert!(sheet.placed_symbol_images().is_empty());
    sheet.lib_symbols.insert("lib:logo".into(), lib);
    sheet.lib_symbols.insert("lib:plain".into(), plain);
    for (lib_id, x) in [("lib:logo", 100.0), ("lib:plain", 0.0), ("lib:gone", 0.0)] {
        sheet.symbols.push(Symbol {
            lib_id: lib_id.into(),
            position: Point::new(x, 50.0),
            unit: 1,
            ..Default::default()
        });
    }
    sheet.symbols.push(Symbol {
        lib_id: "lib:logo".into(),
        position: Point::new(200.0, 50.0),
        rotation: 90.0,
        unit: 1,
        ..Default::default()
    });
    let drawn = sheet.placed_symbol_images();
    assert_eq!(drawn.len(), 2);
    assert!(close(drawn[0].top_left, Point::new(101.0, 47.0)));
    assert!(close(drawn[1].top_left, Point::new(197.0, 49.0)));
    assert_eq!(sheet.body_images().count(), 1);
}
