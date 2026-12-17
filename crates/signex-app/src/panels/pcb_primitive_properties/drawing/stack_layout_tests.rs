//! #3618 review: in the Via Stack (and a through-hole pad's Pad Stack) no
//! text sits on a drawing or on other text. Every label of the top view and
//! of the kit side view has a band of its own: its fitted box (the one the
//! widget draws, `fitted_label_boxes`) stays inside the drawing and clear of
//! every drawn primitive's bounding box and of every other label's box, at
//! the scales the dock fits the drawings to. A wash, the ground under the
//! copper rows, is not a primitive a label must avoid.

use iced::{Point, Rectangle, Size};
use pcb_geom::ItemRef;
use signex_types::pcb_layer::{CopperLayer, InnerCopper};
use signex_types::pcb_pad_mask::MaskValue;
use signex_types::pcb_via_protection::{PlugSide, ViaFill, ViaProtection};
use signex_widgets::property_illustration::{
    Fit, Illustration, Metrics, Primitive, Tint, fitted_label_boxes,
};
use uuid::Uuid;

use super::fixture::common;
use crate::app::Signex;
use crate::kit::route_drawing::via_section_illustration;
use crate::panels::PanelContext;
use crate::panels::pcb_primitive_properties::rows::Look;
use crate::panels::pcb_primitive_properties::side_view::{SideSizes, spec};
use crate::panels::pcb_primitive_properties::{
    MaskSideFacts, PadFacts, PadMaskFacts, SideViewFacts, TS, ViaFacts,
};

/// The drawing's scale on screen: at most the view box, and a narrow dock
/// fits it smaller (as `layout_tests`).
const SCALES: [f32; 2] = [0.9, 1.0];

fn context() -> PanelContext {
    let (app, _boot) = Signex::new();
    app.document_view.panel_ctx.clone()
}

fn plain(text: &str) -> String {
    text.replace(['\u{2068}', '\u{2069}'], "")
}

fn inner(n: u8) -> CopperLayer {
    CopperLayer::Inner(InnerCopper::new(n).expect("an inner layer"))
}

fn side(span: (usize, usize), bare: &[usize]) -> SideViewFacts {
    let layers = [CopperLayer::Top, inner(1), inner(2), CopperLayer::Bottom];
    SideViewFacts {
        copper: layers.into_iter().zip([0.079, 1.4, 0.079, 0.0]).collect(),
        span,
        bare_rows: bare.to_vec(),
        depth_mm: 1.58,
        is_micro: false,
    }
}

/// A placed via, 0.6 / 0.3, on four layers.
fn via(span: (usize, usize), bare: &[usize], protection: ViaProtection) -> ViaFacts {
    ViaFacts {
        common: common(vec![ItemRef::Via(Uuid::from_u128(1))]),
        x: None,
        y: None,
        diameter: Some(0.6),
        hole: Some(0.3),
        span: Some("Thru 1:4".into()),
        span_ends: (None, None),
        layers: Vec::new(),
        locked: Some(false),
        mode: None,
        layer_sizes: Vec::new(),
        top: MaskSideFacts::default(),
        bottom: MaskSideFacts::default(),
        from_hole_edge: Some(false),
        types: Vec::new(),
        via_type: None,
        type_size: Some((0.6, 0.3)),
        overridden: Some(false),
        overridden_sizes: None,
        protection: Some(protection),
        drill_pair: Some("Through 1–4".into()),
        finished_hole: Some(0.25),
        min_drill: None,
        reaches: (span.0 == 0, span.1 == 3),
        view_layer: None,
        side: Some(side(span, bare)),
    }
}

/// A plated through-hole pad 1.7 across with a 1.0 hole, L3 ring removed.
fn th_pad() -> PadFacts {
    let rule = PadMaskFacts {
        manual: Some(false),
        value: Some(MaskValue::ZERO),
        editable: true,
    };
    PadFacts {
        common: common(vec![ItemRef::Pad {
            footprint: Uuid::from_u128(1),
            pad: Uuid::from_u128(2),
        }]),
        designator: Some("1".into()),
        layer: None,
        x: None,
        y: None,
        rotation: None,
        size_x: Some(1.7),
        size_y: Some(1.7),
        hole: Some(1.0),
        has_hole: true,
        shape: None,
        shapes: Vec::new(),
        mode: None,
        layer_sizes: Vec::new(),
        component_designator: Some("J2".into()),
        plated: Some(true),
        paste_mask: rule,
        solder_mask: rule,
        side: Some(side((0, 3), &[2])),
    }
}

/// The bounding box of `primitive` in view units; `None` for text.
fn bounds_of(primitive: &Primitive, fit: &Fit, metrics: &Metrics) -> Option<Rectangle> {
    let points: Vec<Point> = match primitive {
        Primitive::Line { from, to } => vec![*from, *to],
        Primitive::Rect { rect } | Primitive::RoundedRect { rect, .. } => vec![
            rect.position(),
            Point::new(rect.x + rect.width, rect.y + rect.height),
        ],
        Primitive::Circle { center, radius } | Primitive::Arc { center, radius, .. } => vec![
            Point::new(center.x - radius, center.y - radius),
            Point::new(center.x + radius, center.y + radius),
        ],
        Primitive::Polyline { points, .. } => points.clone(),
        Primitive::Band { points, width, .. } => points
            .iter()
            .flat_map(|p| {
                let h = width / 2.0;
                [Point::new(p.x - h, p.y - h), Point::new(p.x + h, p.y + h)]
            })
            .collect(),
        Primitive::Callout(c) => {
            // A short span is drawn with its line run past both ends.
            let (dx, dy) = (c.to.x - c.from.x, c.to.y - c.from.y);
            let span = fit.length(dx.hypot(dy));
            let over = if span < metrics.short_span() && span > 0.0 {
                metrics.short_overhang() / span
            } else {
                0.0
            };
            let mut points = vec![
                Point::new(c.from.x - dx * over, c.from.y - dy * over),
                Point::new(c.to.x + dx * over, c.to.y + dy * over),
            ];
            for (a, b) in &c.extensions {
                points.extend([*a, *b]);
            }
            points
        }
        Primitive::Leader(l) => vec![l.at, l.label_at],
        Primitive::Label(_) => return None,
    };
    let (mut lo, mut hi) = (points[0], points[0]);
    for p in &points {
        lo = Point::new(lo.x.min(p.x), lo.y.min(p.y));
        hi = Point::new(hi.x.max(p.x), hi.y.max(p.y));
    }
    Some(fit.rect(Rectangle::new(lo, Size::new(hi.x - lo.x, hi.y - lo.y))))
}

/// Whether two closed boxes share a point.
fn meet(a: &Rectangle, b: &Rectangle) -> bool {
    a.x.max(b.x) <= (a.x + a.width).min(b.x + b.width)
        && a.y.max(b.y) <= (a.y + a.height).min(b.y + b.height)
}

/// Every label of `drawing` is inside it, off every primitive and off every
/// other label, at every scale.
fn assert_text_clear(drawing: &Illustration, what: &str) {
    let view = drawing.view_size();
    for scale in SCALES {
        let bounds = Size::new(view.width * scale, view.height * scale);
        assert_text_clear_in(drawing, bounds, &format!("{what} at {scale}"));
    }
}

/// As `assert_text_clear`, for `drawing` drawn in `bounds`.
fn assert_text_clear_in(drawing: &Illustration, bounds: Size, what: &str) {
    let view = drawing.view_size();
    let metrics = Metrics::new(TS.caption);
    let scale = format!("{bounds:?}");
    {
        let fit = Fit::new(view, bounds);
        let shapes: Vec<(Rectangle, String)> = drawing
            .visible_parts()
            .filter(|p| {
                let ground =
                    p.style.stroke.is_none() && p.style.fill.is_some_and(|f| f.tint == Tint::Wash);
                !ground
            })
            .filter_map(|p| {
                bounds_of(&p.primitive, &fit, &metrics).map(|b| (b, format!("{:?}", p.primitive)))
            })
            .collect();
        let labels = fitted_label_boxes(drawing, bounds, TS.caption);
        for (i, (text, label)) in labels.iter().enumerate() {
            let text = plain(text);
            let inside = label.x >= 0.0
                && label.y >= 0.0
                && label.x + label.width <= bounds.width
                && label.y + label.height <= bounds.height;
            assert!(
                inside,
                "{what} at {scale}: {text:?} {label:?} leaves {bounds:?}"
            );
            if let Some((b, shape)) = shapes.iter().find(|(b, _)| meet(label, b)) {
                panic!("{what} at {scale}: {text:?} {label:?} is on {b:?} {shape}");
            }
            for (other, other_box) in &labels[i + 1..] {
                assert!(
                    !meet(label, other_box),
                    "{what} at {scale}: {text:?} {label:?} is on {:?} {other_box:?}",
                    plain(other)
                );
            }
        }
    }
}

/// The Via Stack's two drawings of `f`: the top view and the side view.
fn assert_via_stack_clear(f: &ViaFacts, what: &str) {
    let ctx = context();
    let look = Look::of(&ctx);
    assert_text_clear(
        &super::via::illustration(look, f, None),
        &format!("{what} top view"),
    );
    let s = spec(
        look,
        f.side.as_ref().expect("a side view"),
        &SideSizes::of_via(f).expect("shared sizes"),
    );
    assert_text_clear(&via_section_illustration(&s), &format!("{what} side view"));
}

#[test]
fn a_tented_vias_stack_keeps_its_text_clear() {
    let p = ViaProtection {
        tented_top: true,
        tented_bottom: true,
        ..ViaProtection::default()
    };
    assert_via_stack_clear(&via((0, 3), &[], p), "tented");
}

#[test]
fn a_plugged_vias_stack_keeps_its_text_clear() {
    let p = ViaProtection {
        fill: ViaFill::Plugged,
        plug_from: PlugSide::Top,
        ..ViaProtection::default()
    };
    assert_via_stack_clear(&via((0, 3), &[], p), "plugged");
}

/// Filled, capped and with its L2 ring removed: the bare row's caption too.
#[test]
fn a_capped_vias_stack_keeps_its_text_clear() {
    let p = ViaProtection {
        fill: ViaFill::Resin,
        capped: true,
        ..ViaProtection::default()
    };
    assert_via_stack_clear(&via((0, 3), &[1], p), "capped");
}

#[test]
fn a_blind_vias_stack_keeps_its_text_clear() {
    assert_via_stack_clear(&via((0, 1), &[], ViaProtection::default()), "blind");
}

/// A through-hole pad's side view (the kit's) keeps its text clear; its top
/// view keeps the Hole label inside the pad (mockup row 97), checked
/// against the strokes in `layout_tests`.
#[test]
fn a_through_hole_pads_side_view_keeps_its_text_clear() {
    let ctx = context();
    let f = th_pad();
    let s = spec(
        Look::of(&ctx),
        f.side.as_ref().expect("a side view"),
        &SideSizes::of_pad(&f).expect("shared sizes"),
    );
    assert_text_clear(&via_section_illustration(&s), "through-hole pad side view");
}

/// The top view's header names the protection type in full when the
/// panel's width holds it, measured with the drawing's own text metrics,
/// and by its short name when it does not; either way no text overlaps.
#[test]
fn the_header_names_the_type_in_full_when_the_panel_is_wide_enough() {
    use signex_types::pcb_via_protection::Ipc4761;
    let ctx = context();
    let look = Look::of(&ctx);
    let class = Ipc4761::IVB;
    let f = via((0, 3), &[], class.preset().expect("a Type IV-b preset"));
    let full = plain(
        &look
            .t(crate::panels::pcb_primitive_properties::class_label(class))
            .into_string(),
    );
    let short = plain(
        &crate::panels::pcb_primitive_properties::class_short(&ctx.i18n, class).into_string(),
    );
    assert!(full.starts_with(&short) && full.len() > short.len());
    for (width, in_full) in [(600.0_f32, true), (240.0, false)] {
        let drawing = super::via::illustration(look, &f, Some(width));
        let header = drawing
            .visible_parts()
            .find_map(|p| match &p.primitive {
                Primitive::Label(l) if plain(l.text.as_str()).starts_with("Through 1–4") => {
                    Some(plain(l.text.as_str()))
                }
                _ => None,
            })
            .expect("the header");
        assert_eq!(header.contains(&full), in_full, "{width} px: {header:?}");
        assert!(header.contains(&short), "{width} px: {header:?}");
        let bounds = Size::new(width, drawing.height_in_em() * TS.caption);
        assert_text_clear_in(&drawing, bounds, &format!("top view at {width} px"));
    }
}
