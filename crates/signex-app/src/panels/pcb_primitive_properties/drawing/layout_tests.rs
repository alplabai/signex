//! Mockup rows 95 and 97 (#3461): the callout labels of the track and pad
//! illustrations stand clear of the drawing's strokes, in Graphite Light and
//! Dark. A label's box is the one the widget fits (`fitted_label_boxes`); it
//! is tested against every line, outline, band and dimension line of the
//! drawing, at the dock widths the 14-caption-high drawing is fitted to.

use iced::{Point, Rectangle, Size};
use pcb_geom::ItemRef;
use signex_i18n::I18n;
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use signex_types::pcb_pad_mask::MaskValue;
use signex_types::theme::{ThemeId, theme_tokens};
use signex_widgets::property_illustration::{
    Fit, Illustration, Metrics, Primitive, fitted_label_boxes,
};
use uuid::Uuid;

use super::fixture::common;
use crate::app::Signex;
use crate::panels::pcb_primitive_properties::rows::Look;
use crate::panels::pcb_primitive_properties::{PadFacts, PadMaskFacts, PairFacts, TS, TrackFacts};

/// The drawing's scale on screen: the widget is at most as tall as the view
/// box, and a narrow dock fits it smaller.
const SCALES: [f32; 2] = [0.9, 1.0];
/// Slack on the drawing's edge, px.
const EDGE: f32 = 0.01;
const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

fn plain(text: &str) -> String {
    text.replace(['\u{2068}', '\u{2069}'], "")
}

/// A stroke on screen: its two ends and its half thickness.
type Stroke = (Point, Point, f32);

fn push_path(out: &mut Vec<Stroke>, fit: &Fit, points: &[Point], closed: bool, half: f32) {
    for pair in points.windows(2) {
        out.push((fit.point(pair[0]), fit.point(pair[1]), half));
    }
    if let (true, Some(first), Some(last)) = (closed, points.first(), points.last()) {
        out.push((fit.point(*last), fit.point(*first), half));
    }
}

/// Everything of `drawing` that a label must not run through, on screen.
fn strokes(drawing: &Illustration, fit: &Fit, metrics: &Metrics) -> Vec<Stroke> {
    let mut out = Vec::new();
    for part in drawing.visible_parts() {
        match &part.primitive {
            Primitive::Line { from, to } => push_path(&mut out, fit, &[*from, *to], false, 0.0),
            Primitive::Rect { rect } | Primitive::RoundedRect { rect, .. } => {
                let corners = [
                    rect.position(),
                    Point::new(rect.x + rect.width, rect.y),
                    Point::new(rect.x + rect.width, rect.y + rect.height),
                    Point::new(rect.x, rect.y + rect.height),
                ];
                push_path(&mut out, fit, &corners, true, 0.0);
            }
            Primitive::Circle { center, radius } => {
                let ring: Vec<Point> = (0..32)
                    .map(|i| {
                        let a = i as f32 / 32.0 * std::f32::consts::TAU;
                        Point::new(center.x + radius * a.cos(), center.y + radius * a.sin())
                    })
                    .collect();
                push_path(&mut out, fit, &ring, true, 0.0);
            }
            Primitive::Polyline { points, is_closed } => {
                push_path(&mut out, fit, points, *is_closed, 0.0);
            }
            Primitive::Band { points, width, .. } => {
                push_path(&mut out, fit, points, false, fit.length(*width) / 2.0);
            }
            Primitive::Callout(c) => {
                let (a, b) = (fit.point(c.from), fit.point(c.to));
                let (dx, dy) = (b.x - a.x, b.y - a.y);
                let span = dx.hypot(dy);
                // A short span is drawn with its line run past both ends.
                let over = if span < metrics.short_span() && span > 0.0 {
                    metrics.short_overhang() / span
                } else {
                    0.0
                };
                out.push((
                    Point::new(a.x - dx * over, a.y - dy * over),
                    Point::new(b.x + dx * over, b.y + dy * over),
                    0.0,
                ));
                for (from, to) in &c.extensions {
                    push_path(&mut out, fit, &[*from, *to], false, 0.0);
                }
            }
            Primitive::Arc { .. } | Primitive::Leader(_) | Primitive::Label(_) => {}
        }
    }
    out
}

/// Whether the stroke from `a` to `b`, `half` thick, touches `label`.
fn touches(label: Rectangle, (a, b, half): Stroke) -> bool {
    let wide = Rectangle {
        x: label.x - half,
        y: label.y - half,
        width: label.width + 2.0 * half,
        height: label.height + 2.0 * half,
    };
    let length = (b.x - a.x).hypot(b.y - a.y);
    let steps = (length * 4.0).ceil().max(1.0) as usize;
    (0..=steps).any(|i| {
        let t = i as f32 / steps as f32;
        wide.contains(Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t))
    })
}

/// The label that starts with each of `names` stands inside the drawing and
/// touches none of its strokes, at every scale.
fn assert_labels_clear(drawing: &Illustration, names: &[&str], what: &str) {
    let view = drawing.view_size();
    let metrics = Metrics::new(TS.caption);
    for scale in SCALES {
        let bounds = Size::new(view.width * scale, view.height * scale);
        let fit = Fit::new(view, bounds);
        let strokes = strokes(drawing, &fit, &metrics);
        let boxes = fitted_label_boxes(drawing, bounds, TS.caption);
        for name in names {
            let (text, label) = boxes
                .iter()
                .find(|(t, _)| plain(t).starts_with(name))
                .unwrap_or_else(|| panic!("{what}: no {name:?} label in {boxes:?}"));
            let is_inside = label.x >= -EDGE
                && label.y >= -EDGE
                && label.x + label.width <= bounds.width + EDGE
                && label.y + label.height <= bounds.height + EDGE;
            assert!(
                is_inside,
                "{what} at {scale}: {text:?} {label:?} leaves the drawing"
            );
            if let Some(stroke) = strokes.iter().find(|s| touches(*label, **s)) {
                panic!("{what} at {scale}: {text:?} {label:?} runs into the stroke {stroke:?}");
            }
        }
    }
}

fn track(width: f64, items: Vec<ItemRef>, pair: Option<PairFacts>) -> TrackFacts {
    TrackFacts {
        common: common(items),
        location: None,
        layer: None,
        layers: Vec::new(),
        width: Some(width),
        end_cap: Some(signex_types::pcb_end_cap::EndCap::Round),
        start: (None, None),
        end: (None, None),
        length_mm: None,
        locked: Some(false),
        paste_mask: None,
        solder_mask: None,
        tented: (Some(false), Some(false)),
        mask_open: true,
        pair,
    }
}

fn selected() -> Vec<ItemRef> {
    vec![ItemRef::Track(Uuid::nil())]
}

fn pair(gap_mm: Option<f64>) -> PairFacts {
    PairFacts {
        name: "USB_D".into(),
        positive: "USB_D+".into(),
        negative: "USB_D-".into(),
        paired_net: Some("USB_D-".into()),
        gap_mm,
        tracks: Vec::new(),
    }
}

/// The track illustration is drawn from the same data in either theme; the
/// themes only recolour it, so one build stands for both.
#[test]
fn the_width_label_is_clear_of_its_tick_and_the_track() {
    let i18n = I18n::en_us();
    for width in [0.25, 1.0] {
        let single = super::track::illustration(&i18n, &track(width, selected(), None));
        assert_labels_clear(&single, &["Width"], &format!("track {width} mm"));
    }
    let placing = super::track::illustration(&i18n, &track(0.25, Vec::new(), None));
    assert_labels_clear(&placing, &["Width"], "a track being placed");
}

#[test]
fn a_pairs_gap_and_width_labels_are_clear_of_both_tracks() {
    let i18n = I18n::en_us();
    for gap in [Some(0.15), None] {
        let facts = track(0.25, selected(), Some(pair(gap)));
        let drawing = super::track::illustration(&i18n, &facts);
        assert_labels_clear(&drawing, &["Width", "Gap"], &format!("pair, gap {gap:?}"));
    }
}

fn pad(size: (f64, f64), hole: Option<f64>) -> PadFacts {
    let rule = PadMaskFacts {
        manual: Some(false),
        value: Some(MaskValue::ZERO),
        editable: false,
    };
    PadFacts {
        common: common(vec![ItemRef::Pad {
            footprint: Uuid::from_u128(1),
            pad: Uuid::from_u128(2),
        }]),
        designator: Some("2".into()),
        layer: Some(("L1 (Top)".into(), Some(PcbLayer::Copper(CopperLayer::Top)))),
        x: None,
        y: None,
        rotation: None,
        size_x: Some(size.0),
        size_y: Some(size.1),
        hole,
        has_hole: hole.is_some(),
        shape: None,
        shapes: Vec::new(),
        mode: None,
        layer_sizes: Vec::new(),
        component_designator: Some("U1".into()),
        plated: hole.map(|_| true),
        paste_mask: rule,
        solder_mask: rule,
        side: None,
    }
}

/// The X-Size and Y-Size labels stand clear of the pad, its openings and
/// the dimension lines, for flat, wide and square pads and a through-hole.
#[test]
fn the_pad_size_labels_are_clear_of_the_pad_in_light_and_dark() {
    for id in THEMES {
        let (app, _boot) = Signex::new();
        let mut ctx = app.document_view.panel_ctx.clone();
        ctx.tokens = theme_tokens(id);
        let look = Look::of(&ctx);
        for (size, hole) in [
            ((1.0, 0.7), None),
            ((2.0, 1.0), None),
            ((5.6, 5.6), None),
            ((5.6, 5.6), Some(1.0)),
        ] {
            let drawing = super::pad::illustration(look, &pad(size, hole));
            assert_labels_clear(
                &drawing,
                &["X-Size", "Y-Size"],
                &format!("{id:?} pad {size:?} hole {hole:?}"),
            );
        }
    }
}

/// S77 (mockup row 99): the pour's Clearance label stands inside the
/// drawing with room to the right edge, not against it.
#[test]
fn the_clearance_label_keeps_clear_of_the_right_edge_in_light_and_dark() {
    let mut pour = super::fixture::pour();
    pour.clearance = Some(0.3);
    // The drawing is built from the facts alone; both themes get the same
    // label boxes, and both are checked.
    for id in THEMES {
        let drawing = super::zone::illustration(&pour, &I18n::en_us());
        let view = drawing.view_size();
        for scale in SCALES {
            let bounds = Size::new(view.width * scale, view.height * scale);
            let boxes = fitted_label_boxes(&drawing, bounds, TS.caption);
            let (_, label) = boxes
                .iter()
                .find(|(t, _)| plain(t).starts_with("Clearance"))
                .expect("a Clearance label");
            assert!(label.x >= -EDGE, "{id:?} at {scale}: {label:?}");
            assert!(
                label.x + label.width <= bounds.width - 20.0 * scale,
                "{id:?} at {scale}: {label:?} is against the right edge"
            );
        }
    }
}
