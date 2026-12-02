use super::*;

const GROUND: Rgb = (1.0, 1.0, 1.0);
const INK: Rgb = (1.0, 0.0, 0.0);

fn line(a: [f64; 2], b: [f64; 2]) -> ArtStroke {
    ArtStroke {
        shape: ArtShape::Polyline {
            points: vec![a, b],
            closed: false,
        },
        rgb: INK,
        filled: false,
        width_px: 3.0,
    }
}

fn decode(png: &[u8]) -> Pixmap {
    Pixmap::decode_png(png).expect("a PNG")
}

fn pixel(pixmap: &Pixmap, x: u32, y: u32) -> (u8, u8, u8) {
    let p = pixmap.pixel(x, y).expect("inside");
    (p.red(), p.green(), p.blue())
}

#[test]
fn a_line_is_drawn_where_the_region_puts_it_at_the_asked_size() {
    let art = [line([0.0, 5.0], [10.0, 5.0])];
    let region = ViewRect::from_corners([0.0, 0.0], [10.0, 10.0]);
    let png = render_png(&art, region, 100, 100, GROUND).expect("drawn");
    let image = decode(&png);
    assert_eq!((image.width(), image.height()), (100, 100));
    assert_eq!(
        pixel(&image, 50, 50),
        (255, 0, 0),
        "the line crosses the middle"
    );
    assert_eq!(
        pixel(&image, 50, 10),
        (255, 255, 255),
        "the ground elsewhere"
    );
}

#[test]
fn a_wide_image_shows_more_of_the_world_left_and_right() {
    let region = ViewRect::from_corners([0.0, 0.0], [10.0, 10.0]);
    let shown = image_bounds(region, 200, 100).expect("a size");
    assert_eq!(shown.min, [-5.0, 0.0]);
    assert_eq!(shown.max, [15.0, 10.0]);
}

#[test]
fn a_size_past_the_cap_or_of_zero_is_refused() {
    let region = ViewRect::from_corners([0.0, 0.0], [10.0, 10.0]);
    for (w, h) in [
        (0, 10),
        (10, 0),
        (MAX_VIEW_EDGE_PX + 1, 10),
        (10, MAX_VIEW_EDGE_PX + 1),
    ] {
        assert_eq!(
            render_png(&[], region, w, h, GROUND),
            Err(ViewRasterError::Size {
                width: w,
                height: h
            })
        );
    }
    assert!(check_size(MAX_VIEW_EDGE_PX, MAX_VIEW_EDGE_PX).is_ok());
}

#[test]
fn a_region_without_area_is_refused() {
    let flat = ViewRect::from_corners([0.0, 0.0], [10.0, 0.0]);
    assert_eq!(
        render_png(&[], flat, 10, 10, GROUND),
        Err(ViewRasterError::EmptyRegion)
    );
    let nan = ViewRect::from_corners([f64::NAN, 0.0], [10.0, 10.0]);
    assert!(!nan.has_area());
}

#[test]
fn the_bounds_take_every_finite_stroke_and_padding_gives_a_line_an_area() {
    let art = [
        line([0.0, 0.0], [10.0, 0.0]),
        ArtStroke {
            shape: ArtShape::Circle {
                center: [20.0, 0.0],
                radius: 1.0,
            },
            filled: true,
            ..line([0.0, 0.0], [0.0, 0.0])
        },
        line([f64::NAN, 0.0], [100.0, 0.0]),
    ];
    let bounds = art_bounds(&art).expect("bounds");
    assert_eq!(bounds.min, [0.0, -1.0]);
    assert_eq!(bounds.max, [21.0, 1.0]);
    assert_eq!(art_bounds(&[]), None);
    let single = art_bounds(&[line([0.0, 0.0], [10.0, 0.0])]).unwrap();
    assert!(!single.has_area());
    assert!(single.padded(0.05, 1.0).has_area());
}
