//! Mockup row 93 (LA1 A9): the callout labels of the board illustration stand
//! clear of each other and of the drawing's strokes at the mockup's 300 px
//! dock, in Light and Dark. A label's box is the one the widget fits
//! (`fitted_label_boxes`); it is tested against every line, outline,
//! dimension line and mark of the drawing (the visible grid is off).

use iced::{Point, Rectangle, Size};
use signex_types::theme::{ThemeId, theme_tokens};
use signex_widgets::property_illustration::{
    Fit, Illustration, IllustrationHover, Primitive, fitted_label_boxes,
};

use super::{MOCKUP_DOCK, SP, context};
use crate::panels::pcb_board_properties::chrome::Form;
use crate::panels::pcb_board_properties::drawing;
use crate::styles::TypeScale;

const TS: TypeScale = TypeScale::DEFAULT;
/// Slack on the drawing's edge, px.
const EDGE: f32 = 0.5;
/// Height of the widget in captions (`drawing::HEIGHT_EM`).
const HEIGHT_EM: f32 = 11.0;

fn plain(text: &str) -> String {
    text.replace(['\u{2068}', '\u{2069}'], "")
}

/// A stroke on screen: its two ends.
type Stroke = (Point, Point);

fn push_path(out: &mut Vec<Stroke>, fit: &Fit, points: &[Point], closed: bool) {
    for pair in points.windows(2) {
        out.push((fit.point(pair[0]), fit.point(pair[1])));
    }
    if let (true, Some(first), Some(last)) = (closed, points.first(), points.last()) {
        out.push((fit.point(*last), fit.point(*first)));
    }
}

/// Everything of `drawing` a label must not run through, on screen.
fn strokes(drawing: &Illustration, fit: &Fit) -> Vec<Stroke> {
    let mut out = Vec::new();
    for part in drawing.visible_parts() {
        match &part.primitive {
            Primitive::Line { from, to } => push_path(&mut out, fit, &[*from, *to], false),
            Primitive::RoundedRect { rect, .. } | Primitive::Rect { rect } => {
                let corners = [
                    rect.position(),
                    Point::new(rect.x + rect.width, rect.y),
                    Point::new(rect.x + rect.width, rect.y + rect.height),
                    Point::new(rect.x, rect.y + rect.height),
                ];
                push_path(&mut out, fit, &corners, true);
            }
            Primitive::Circle { center, radius } => {
                let ring: Vec<Point> = (0..32)
                    .map(|i| {
                        let a = i as f32 / 32.0 * std::f32::consts::TAU;
                        Point::new(center.x + radius * a.cos(), center.y + radius * a.sin())
                    })
                    .collect();
                push_path(&mut out, fit, &ring, true);
            }
            Primitive::Polyline { points, is_closed } => {
                push_path(&mut out, fit, points, *is_closed);
            }
            Primitive::Callout(c) => {
                out.push((fit.point(c.from), fit.point(c.to)));
                for (from, to) in &c.extensions {
                    push_path(&mut out, fit, &[*from, *to], false);
                }
            }
            _ => {}
        }
    }
    out
}

/// Whether the stroke from `a` to `b` touches `label`.
fn touches(label: Rectangle, (a, b): Stroke) -> bool {
    let steps = ((b.x - a.x).hypot(b.y - a.y) * 4.0).ceil().max(1.0) as usize;
    (0..=steps).any(|i| {
        let t = i as f32 / steps as f32;
        label.contains(Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t))
    })
}

/// A board with a snap grid, so the Snap label is drawn too.
fn drawing_of(theme: ThemeId) -> (Illustration, Size) {
    let mut ctx = context(0);
    ctx.tokens = theme_tokens(theme);
    ctx.grid_visible = false;
    let mut summary = ctx.pcb_board.take().expect("a board summary");
    summary.grid_mm = Some(0.05);
    let extent = summary.extent_mm.expect("an outline");
    let hover = IllustrationHover::default();
    let form = Form::new(&ctx, "", &hover);
    let drawn = drawing::illustration(&form, &summary, extent);
    let width = MOCKUP_DOCK - 2.0 * SP.l;
    (drawn, Size::new(width, HEIGHT_EM * TS.caption))
}

#[test]
fn no_illustration_label_overlaps_another_or_the_drawing_at_the_mockup_dock() {
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let (drawn, bounds) = drawing_of(theme);
        let fit = Fit::new(drawn.view_size(), bounds);
        let strokes = strokes(&drawn, &fit);
        let boxes = fitted_label_boxes(&drawn, bounds, TS.caption);
        for wanted in ["Snap", "0, 0"] {
            assert!(
                boxes.iter().any(|(t, _)| plain(t).starts_with(wanted)),
                "{theme:?}: no {wanted:?} label in {boxes:?}"
            );
        }
        for (i, (text, label)) in boxes.iter().enumerate() {
            let text = plain(text);
            assert!(
                label.x >= -EDGE
                    && label.y >= -EDGE
                    && label.x + label.width <= bounds.width + EDGE
                    && label.y + label.height <= bounds.height + EDGE,
                "{theme:?}: {text:?} {label:?} leaves the drawing {bounds:?}"
            );
            if let Some(stroke) = strokes.iter().find(|s| touches(*label, **s)) {
                panic!("{theme:?}: {text:?} {label:?} runs into the stroke {stroke:?}");
            }
            for (other_text, other) in &boxes[i + 1..] {
                assert!(
                    label.intersection(other).is_none(),
                    "{theme:?}: {text:?} {label:?} overlaps {:?} {other:?}",
                    plain(other_text)
                );
            }
        }
    }
}
