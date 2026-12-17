//! #3995, mockup row 124: the pin 1 callout stands clear of pad 1, above
//! the drawing on its outer side, and the fields under the Courtyard,
//! Silkscreen outline and Assembly outline switches start under the
//! switch's label.

use iced::{Point, Rectangle, Size};
use signex_library::Pad;
use signex_widgets::property_illustration::{Fit, Primitive, fitted_label_boxes};

use super::tests::{app_with_pads, panel_ctx, texts};
use crate::layout_probe::LaidOutText;

const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;

/// A SOIC-8 as the stock library lays it out: pads 1 to 4 down the left
/// from the bottom, 5 to 8 up the right, so pad 1 is bottom left on screen.
fn soic_pads() -> Vec<Pad> {
    (1..=8)
        .map(|n: u8| {
            let (x, y) = if n <= 4 {
                (-2.7, 1.905 - f64::from(n - 1) * 1.27)
            } else {
                (2.7, -1.905 + f64::from(n - 5) * 1.27)
            };
            Pad {
                number: n.to_string(),
                size: [1.55, 0.6],
                position: [x, y],
                ..Pad::default()
            }
        })
        .collect()
}

fn overlaps(a: Rectangle, b: Rectangle) -> bool {
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
}

/// Whether the segment from `a` to `b` passes through `rect`.
fn crosses(rect: Rectangle, a: Point, b: Point) -> bool {
    (0..=64).any(|i| {
        let t = i as f32 / 64.0;
        rect.contains(Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t))
    })
}

#[test]
fn the_pin_one_callout_stands_clear_of_pad_one_above_left() {
    let app = app_with_pads(soic_pads());
    let fp = panel_ctx(&app);
    let drawing = super::footprint_illustration::illustration(&fp, &signex_i18n::I18n::en_us())
        .expect("eight pads draw");
    let view = drawing.view_size();
    for scale in [1.0, 1.15] {
        let bounds = Size::new(view.width * scale, view.height * scale);
        let fit = Fit::new(view, bounds);
        // The pads come first, in pad order.
        let pads: Vec<Rectangle> = drawing
            .visible_parts()
            .filter_map(|part| match &part.primitive {
                Primitive::Rect { rect } | Primitive::RoundedRect { rect, .. } => {
                    Some(fit.rect(*rect))
                }
                _ => None,
            })
            .take(8)
            .collect();
        let pad_one = pads[0];
        let dot = drawing
            .visible_parts()
            .find_map(|part| match &part.primitive {
                Primitive::Leader(leader) if leader.label.as_str() == "Pin 1 marker" => {
                    Some(fit.point(leader.at))
                }
                _ => None,
            })
            .expect("the pin 1 leader");
        let boxes = fitted_label_boxes(&drawing, bounds, TS.caption);
        let (_, label) = boxes
            .iter()
            .find(|(text, _)| text == "Pin 1 marker")
            .unwrap_or_else(|| panic!("no pin 1 label in {boxes:?}"));
        for pad in &pads {
            assert!(
                !overlaps(*label, *pad),
                "at {scale}: {label:?} covers the pad at {pad:?}"
            );
        }
        assert!(
            label.y + label.height <= pad_one.y,
            "at {scale}: {label:?} is not above pad 1 at {pad_one:?}"
        );
        assert!(
            label.x < bounds.width / 2.0,
            "at {scale}: {label:?} is not on the left"
        );
        let end = Point::new(label.x, label.center_y());
        assert!(
            !crosses(pad_one, dot, end),
            "at {scale}: the leader {dot:?} -> {end:?} crosses pad 1 at {pad_one:?}"
        );
    }
}

/// The left edge of the first text reading `label`.
fn left_of(texts: &[LaidOutText], label: &str) -> f32 {
    crate::layout_probe::find(texts, label).bounds.x
}

/// Every text reading `label`, top to bottom.
fn all_left_of(texts: &[LaidOutText], label: &str) -> Vec<f32> {
    texts
        .iter()
        .filter(|t| t.text == label)
        .map(|t| t.bounds.x)
        .collect()
}

#[test]
fn the_switch_fields_start_under_their_switch_label() {
    let app = app_with_pads(soic_pads());
    let mut fp = panel_ctx(&app);
    fp.auto_fit_courtyard = true;
    fp.generated.silk_outline = true;
    fp.generated.assembly_outline = true;
    let shown = texts(&app, &fp);
    let courtyard = left_of(&shown, "Courtyard (generated)");
    let silk = left_of(&shown, "Silkscreen outline");
    let name = left_of(&shown, "Name");
    assert!(
        courtyard > name,
        "the switch label is right of the plain rows' labels"
    );
    let near = |a: f32, b: f32| (a - b).abs() <= 1.0;
    let expansion = left_of(&shown, "Expansion");
    assert!(near(expansion, courtyard), "{expansion} vs {courtyard}");
    let widths = all_left_of(&shown, "Line width");
    assert_eq!(widths.len(), 2, "{shown:#?}");
    assert!(near(widths[0], courtyard), "{widths:?} vs {courtyard}");
    assert!(near(widths[1], silk), "{widths:?} vs {silk}");
    for label in ["Pad clearance", "Pin 1 marker"] {
        let at = left_of(&shown, label);
        assert!(near(at, silk), "{label}: {at} vs {silk}");
    }
}
