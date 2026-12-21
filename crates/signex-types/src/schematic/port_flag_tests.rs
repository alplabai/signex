//! #4060 - a port flag's ends follow its stored direction, its wire end is
//! the anchor in every rotation, and its text stays inside the body.

use super::*;
use crate::schematic::{LabelType, Point};

const EM: f64 = 2.0;
const TEXT: f64 = 10.0;

fn pointed_count(flag: &PortFlag) -> usize {
    // A pointed end is a vertex on the centre line other than a flat edge's
    // middle: its neighbours are both off the line.
    let n = flag.outline.len();
    (0..n)
        .filter(|&i| {
            let (x, y) = flag.outline[i];
            let prev = flag.outline[(i + n - 1) % n];
            let next = flag.outline[(i + 1) % n];
            y.abs() < 1e-12 && (prev.0 - x).abs() > 1e-12 && (next.0 - x).abs() > 1e-12
        })
        .count()
}

#[test]
fn each_direction_sets_its_ends() {
    use PortFlagEnd::{Flat, Pointed};
    let cases = [
        ("input", (Pointed, Flat)),
        ("output", (Flat, Pointed)),
        ("bidirectional", (Pointed, Pointed)),
        ("tri_state", (Pointed, Pointed)),
        ("passive", (Flat, Flat)),
        ("", (Flat, Flat)),
        (" Output ", (Flat, Pointed)),
        ("unknown", (Flat, Flat)),
    ];
    for (shape, ends) in cases {
        assert_eq!(port_flag_ends(shape), ends, "{shape:?}");
    }
}

#[test]
fn the_outline_has_a_point_for_each_pointed_end() {
    for (shape, points) in [
        ("input", 1),
        ("output", 1),
        ("bidirectional", 2),
        ("tri_state", 2),
        ("passive", 0),
        ("", 0),
    ] {
        let flag = PortFlag::new(shape, TEXT, EM);
        assert_eq!(
            pointed_count(&flag),
            points,
            "{shape:?}: {:?}",
            flag.outline
        );
    }
}

/// The wire side of an input flag is its tip; of an output flag a flat edge,
/// with the tip at the far end.
#[test]
fn input_points_at_the_wire_and_output_away_from_it() {
    let input = PortFlag::new("input", TEXT, EM);
    assert_eq!(input.outline[0], (0.0, 0.0));
    assert!(input.outline[1].0 > 0.0, "{:?}", input.outline);
    assert!((input.length - input.outline[2].0).abs() < 1e-12);

    let output = PortFlag::new("output", TEXT, EM);
    assert_eq!(output.outline[1].0, 0.0, "flat at the wire");
    let far = output.outline[3];
    assert!(far.1.abs() < 1e-12 && (far.0 - output.length).abs() < 1e-12);
    assert!(far.0 > output.outline[2].0, "pointed far end");
}

#[test]
fn the_text_is_centred_in_the_body() {
    for shape in ["input", "output", "bidirectional", "passive", ""] {
        let flag = PortFlag::new(shape, TEXT, EM);
        let (start, end) = (flag.outline[1].0, flag.outline[2].0);
        let before = flag.text_start - start;
        let after = end - (flag.text_start + TEXT);
        assert!(before > 0.0 && (before - after).abs() < 1e-9, "{shape:?}");
        let half_h = flag.outline[1].1.abs();
        assert!((half_h - EM * PORT_FLAG_HALF_HEIGHT_EM).abs() < 1e-12);
    }
}

/// In each of the four rotations the wire end lands on the anchor and the
/// flag runs along the label's direction.
#[test]
fn every_rotation_keeps_the_wire_end_on_the_anchor() {
    for shape in [
        "input",
        "output",
        "bidirectional",
        "tri_state",
        "passive",
        "",
    ] {
        for rotation in [0.0_f64, 90.0, 180.0, 270.0] {
            let label = Label {
                rotation,
                shape: shape.to_string(),
                ..Label::new("SDA", Point::new(20.0, 30.0), LabelType::Global)
            };
            let flag = PortFlag::of_label(&label, TEXT, EM);
            let world = flag.world_outline(&label);
            let (x0, y0) = world[0];
            assert!(
                (x0 - 20.0).abs() < 1e-9 && (y0 - 30.0).abs() < 1e-9,
                "{shape:?} @ {rotation}: wire end {:?}",
                world[0]
            );
            let (sin, cos) = rotation.to_radians().sin_cos();
            let along = |(x, y): (f64, f64)| (x - 20.0) * cos + (y - 30.0) * sin;
            let reach = world.iter().copied().map(along).fold(f64::MIN, f64::max);
            let back = world.iter().copied().map(along).fold(f64::MAX, f64::min);
            assert!((reach - flag.length).abs() < 1e-9, "{shape:?} @ {rotation}");
            assert!(
                back > -1e-9,
                "{shape:?} @ {rotation}: nothing behind the anchor"
            );
        }
    }
}

#[test]
fn the_em_follows_the_label_size_and_never_drops_below_the_default() {
    let mut label = Label::new("SDA", Point::new(0.0, 0.0), LabelType::Global);
    label.font_size = 0.5;
    assert_eq!(port_flag_glyph_mm(&label), SCHEMATIC_TEXT_MM);
    label.font_size = 4.0;
    let em = port_flag_em_mm(&label, None);
    assert!((em - 4.0 / f64::from(crate::font::mm_per_em(None))).abs() < 1e-12);
}
