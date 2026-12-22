//! #4060 - the canvas draws each port in the shape its direction sets, from
//! the geometry the exports share, with the wire end on the anchor.

use iced::Rectangle;
use signex_types::schematic::{PortFlag, PortFlagEnd, port_flag_ends};

use super::tests::empty_snapshot;
use super::*;

const SHAPES: [&str; 6] = [
    "input",
    "output",
    "bidirectional",
    "tri_state",
    "passive",
    "",
];

fn port(label_type: LabelType, shape: &str, rotation: f64) -> Label {
    Label {
        rotation,
        shape: shape.to_string(),
        ..Label::new("DATA_BUS_0", Point::new(20.0, 30.0), label_type)
    }
}

/// Every direction in every rotation: the outline starts at the anchor, has
/// a vertex more for a pointed far end, and runs along the label.
#[test]
fn each_direction_draws_its_ends_with_the_wire_end_on_the_anchor() {
    for label_type in [LabelType::Global, LabelType::Hierarchical] {
        for shape in SHAPES {
            for rotation in [0.0_f64, 90.0, 180.0, 270.0] {
                let label = port(label_type, shape, rotation);
                let vertices = label::marker_vertices(&label, None);
                let what = format!("{label_type:?} {shape:?} @ {rotation}");
                let (x0, y0) = vertices[0];
                assert!(
                    (x0 - 20.0).abs() < 1e-9 && (y0 - 30.0).abs() < 1e-9,
                    "{what}: wire end {:?}",
                    vertices[0]
                );
                let far_pointed = port_flag_ends(shape).1 == PortFlagEnd::Pointed;
                assert_eq!(vertices.len(), if far_pointed { 6 } else { 5 }, "{what}");

                let (sin, cos) = rotation.to_radians().sin_cos();
                let along = |(x, y): (f64, f64)| (x - 20.0) * cos + (y - 30.0) * sin;
                let back = vertices.iter().copied().map(along).fold(f64::MAX, f64::min);
                assert!(back > -1e-9, "{what}: nothing behind the anchor ({back})");
                let text = along(label::flag_text_anchor(&label, None));
                assert!(text > 0.0, "{what}: text starts in the body ({text})");
            }
        }
    }
}

/// The canvas outline is the shared `PortFlag` for the width it measured:
/// the same shape the exports print.
#[test]
fn the_canvas_outline_is_the_shared_port_geometry() {
    for shape in SHAPES {
        let label = port(LabelType::Global, shape, 0.0);
        let vertices = label::marker_vertices(&label, None);
        let em = signex_types::schematic::port_flag_em_mm(&label, None);
        // Recover the measured text width from the body, then rebuild.
        let flag_len = vertices.iter().map(|v| v.0 - 20.0).fold(f64::MIN, f64::max);
        let probe = PortFlag::of_label(&label, 0.0, em);
        let text_mm = flag_len - probe.length;
        let shared = PortFlag::of_label(&label, text_mm, em).world_outline(&label);
        assert_eq!(vertices.len(), shared.len(), "{shape:?}");
        for (got, want) in vertices.iter().zip(&shared) {
            assert!(
                (got.0 - want.0).abs() < 1e-9 && (got.1 - want.1).abs() < 1e-9,
                "{shape:?}: {vertices:?} vs {shared:?}"
            );
        }
    }
}

/// A port on the sheet is filled with a light tint of the wire colour.
#[test]
fn a_port_on_the_sheet_is_tinted_with_the_wire_colour() {
    let mut sheet = empty_snapshot();
    sheet.labels.push(port(LabelType::Global, "input", 0.0));
    let transform = ScreenTransform {
        offset_x: 0.0,
        offset_y: 0.0,
        scale: 1.0,
        device_px_per_logical_px: signex_types::schematic::UNSCALED_DEVICE_PX_PER_LOGICAL_PX,
    };
    let colors = signex_types::theme::canvas_colors(signex_types::theme::ThemeId::GraphiteDark);
    let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(800.0, 600.0));
    let snap = build_renderer_snapshot(
        &sheet,
        &transform,
        &colors,
        bounds,
        None,
        Default::default(),
    );
    let first =
        label::marker_vertices_with(Some(WidthSources::of(&sheet)), &sheet.labels[0], None)[0];
    let flag = snap
        .polygons
        .iter()
        .find(|p| p.vertices.first() == Some(&[first.0 as f32, first.1 as f32]))
        .expect("the flag is drawn");
    let wire = to_iced(&colors.wire);
    assert_eq!(
        flag.fill_color,
        [
            wire.r,
            wire.g,
            wire.b,
            signex_types::schematic::PORT_FLAG_TINT_ALPHA
        ]
    );
}
