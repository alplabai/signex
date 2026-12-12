//! The drawn lines a label keeps clear of (#3347): the dimension line of
//! every callout and the outline of every drawn object, so a label never
//! covers the line it names or the part it describes. An object outline is
//! a solid stroke in the object ink or a document colour (see [`Ink`]); grid
//! rules, dashed construction lines, leaders and labels are not obstacles.
//! A small filled mark (a dot, a tick, a snap-grid sample) is one too: a
//! fill no larger than `SMALL_MARK_EM` captions either way, whatever its ink.
//! A larger fill (a board area, a band) is not; a label may sit on it.

use iced::{Point, Rectangle, Size};

use super::callout_layout::TOUCH_TOLERANCE;
use super::draw::BAND_EDGE_STROKES;
use super::geometry::{Fit, callout_geometry};
use super::illustration::Part;
use super::metrics::Metrics;
use super::primitive::Primitive;
use super::style::{Ink, Paint, Stroke, Weight};

/// The pieces a circle or an arc is cut into.
const CURVE_PIECES: usize = 16;
/// The largest filled mark, in captions either way, that a label keeps off:
/// a mark no taller than a line of text would be hidden by a label on it.
const SMALL_MARK_EM: f32 = 1.0;

/// The drawn lines of one part, in screen space.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Obstacle {
    segments: Vec<(Point, Point)>,
    /// Half the drawn width of the lines.
    half_width: f32,
    /// The box around the lines, their width included.
    bounds: Rectangle,
}

impl Obstacle {
    /// `None` for a part that draws no line.
    fn new(segments: Vec<(Point, Point)>, half_width: f32) -> Option<Self> {
        let mut ends = segments.iter().flat_map(|(a, b)| [*a, *b]);
        let first = ends.next()?;
        let (mut min, mut max) = (first, first);
        for p in ends {
            min = Point::new(min.x.min(p.x), min.y.min(p.y));
            max = Point::new(max.x.max(p.x), max.y.max(p.y));
        }
        let bounds = Rectangle::new(
            Point::new(min.x - half_width, min.y - half_width),
            Size::new(
                max.x - min.x + 2.0 * half_width,
                max.y - min.y + 2.0 * half_width,
            ),
        );
        Some(Self {
            segments,
            half_width,
            bounds,
        })
    }

    /// The box around the drawn lines, their width included.
    pub fn bounds(&self) -> Rectangle {
        self.bounds
    }

    /// True when `rect` comes closer than `clearance` to a drawn line.
    pub fn crowds(&self, rect: Rectangle, clearance: f32) -> bool {
        let reach = clearance + self.half_width - TOUCH_TOLERANCE;
        let wide = Rectangle::new(
            Point::new(rect.x - reach, rect.y - reach),
            Size::new(rect.width + 2.0 * reach, rect.height + 2.0 * reach),
        );
        self.segments.iter().any(|s| meets(wide, *s))
    }
}

/// The lines of `part` a label keeps clear of, if it draws any.
pub(super) fn obstacle_of(part: &Part, fit: &Fit, metrics: &Metrics) -> Option<Obstacle> {
    let half = |weight: Weight| metrics.stroke() * weight.factor() / 2.0;
    match &part.primitive {
        Primitive::Callout(callout) => {
            let line = callout_geometry(callout, fit, metrics).line;
            Obstacle::new(vec![line], half(Weight::Thin))
        }
        Primitive::Leader(_) | Primitive::Label(_) => None,
        // A band always draws its edge, in the object ink without a stroke.
        Primitive::Band { points, width, .. } => {
            if part.style.stroke.is_some_and(|s| !is_object_outline(s)) {
                return None;
            }
            let edge = fit.length(*width) + BAND_EDGE_STROKES * metrics.stroke();
            Obstacle::new(
                chain(points.iter().map(|p| fit.point(*p)), false),
                edge / 2.0,
            )
        }
        shape => {
            if let Some(stroke) = part.style.stroke.filter(|s| is_object_outline(*s)) {
                return Obstacle::new(outline(shape, fit), half(stroke.weight));
            }
            part.style.fill?;
            let mark = Obstacle::new(outline(shape, fit), 0.0)?;
            is_small_mark(mark.bounds(), metrics).then_some(mark)
        }
    }
}

/// True for a fill no larger than `SMALL_MARK_EM` captions either way.
fn is_small_mark(bounds: Rectangle, metrics: &Metrics) -> bool {
    bounds.width.max(bounds.height) <= metrics.text_size * SMALL_MARK_EM
}

/// True for the solid stroke of an object's edge.
fn is_object_outline(stroke: Stroke) -> bool {
    !stroke.is_dashed
        && matches!(
            stroke.paint,
            Paint::Ink(Ink::Secondary) | Paint::Document(_)
        )
}

/// The outline of a drawn shape as straight segments; a curve is cut into
/// `CURVE_PIECES` and a rounded rectangle keeps its square corners.
fn outline(shape: &Primitive, fit: &Fit) -> Vec<(Point, Point)> {
    match shape {
        Primitive::Line { from, to } => vec![(fit.point(*from), fit.point(*to))],
        Primitive::Rect { rect } | Primitive::RoundedRect { rect, .. } => {
            let r = fit.rect(*rect);
            let corners = [
                Point::new(r.x, r.y),
                Point::new(r.x + r.width, r.y),
                Point::new(r.x + r.width, r.y + r.height),
                Point::new(r.x, r.y + r.height),
            ];
            chain(corners.into_iter(), true)
        }
        Primitive::Circle { center, radius } => chain(
            curve(
                fit.point(*center),
                fit.length(*radius),
                0.0,
                std::f32::consts::TAU,
            ),
            true,
        ),
        Primitive::Arc {
            center,
            radius,
            start,
            end,
        } => chain(
            curve(fit.point(*center), fit.length(*radius), start.0, end.0),
            false,
        ),
        Primitive::Polyline { points, is_closed } => {
            chain(points.iter().map(|p| fit.point(*p)), *is_closed)
        }
        Primitive::Band { .. }
        | Primitive::Callout(_)
        | Primitive::Leader(_)
        | Primitive::Label(_) => Vec::new(),
    }
}

/// The points of the curve of `radius` round `center` from angle `start` to
/// `end` (y down, as the canvas draws an arc).
fn curve(center: Point, radius: f32, start: f32, end: f32) -> impl Iterator<Item = Point> {
    (0..=CURVE_PIECES).map(move |i| {
        let angle = start + (end - start) * i as f32 / CURVE_PIECES as f32;
        Point::new(
            center.x + radius * angle.cos(),
            center.y + radius * angle.sin(),
        )
    })
}

/// The segments joining `points` in order, closed back to the first.
fn chain(points: impl Iterator<Item = Point>, is_closed: bool) -> Vec<(Point, Point)> {
    let points: Vec<Point> = points.collect();
    let mut segments: Vec<(Point, Point)> = points.windows(2).map(|w| (w[0], w[1])).collect();
    if is_closed && points.len() > 2 {
        segments.push((points[points.len() - 1], points[0]));
    }
    segments
}

/// True when the segment from `a` to `b` touches `rect` (Liang-Barsky
/// clipping of the segment against the box).
fn meets(rect: Rectangle, (a, b): (Point, Point)) -> bool {
    let d = b - a;
    let (mut enter, mut leave) = (0.0_f32, 1.0_f32);
    for (p, q) in [
        (-d.x, a.x - rect.x),
        (d.x, rect.x + rect.width - a.x),
        (-d.y, a.y - rect.y),
        (d.y, rect.y + rect.height - a.y),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
        } else if p < 0.0 {
            enter = enter.max(q / p);
        } else {
            leave = leave.min(q / p);
        }
        if enter > leave {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::property_illustration::Style;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rectangle {
        Rectangle::new(Point::new(x, y), Size::new(w, h))
    }

    #[test]
    fn a_segment_through_or_into_a_box_meets_it_and_one_beside_it_does_not() {
        let r = rect(10.0, 10.0, 20.0, 10.0);
        let through = (Point::new(0.0, 15.0), Point::new(40.0, 15.0));
        let inside = (Point::new(12.0, 12.0), Point::new(14.0, 14.0));
        let beside = (Point::new(0.0, 25.0), Point::new(40.0, 25.0));
        let diagonal_miss = (Point::new(0.0, 12.0), Point::new(8.0, 0.0));
        assert!(meets(r, through));
        assert!(meets(r, inside));
        assert!(!meets(r, beside));
        assert!(!meets(r, diagonal_miss));
    }

    #[test]
    fn a_box_a_clearance_away_from_a_line_is_clear_and_a_closer_one_is_not() {
        let fit = Fit::new(Size::new(100.0, 100.0), Size::new(100.0, 100.0));
        let metrics = Metrics::new(10.0);
        let line = Part::new(
            Primitive::Line {
                from: Point::new(50.0, 0.0),
                to: Point::new(50.0, 100.0),
            },
            Style::edge(),
        );
        let obstacle = obstacle_of(&line, &fit, &metrics).expect("an edge is an obstacle");
        let reach = 2.0 + metrics.stroke() / 2.0;
        assert!(!obstacle.crowds(rect(50.0 + reach, 40.0, 20.0, 10.0), 2.0));
        assert!(obstacle.crowds(rect(50.0 + reach - 0.5, 40.0, 20.0, 10.0), 2.0));
    }

    #[test]
    fn rules_and_dashed_lines_are_no_obstacles() {
        let fit = Fit::new(Size::new(100.0, 100.0), Size::new(100.0, 100.0));
        let metrics = Metrics::new(10.0);
        let line = |style| {
            Part::new(
                Primitive::Line {
                    from: Point::new(0.0, 50.0),
                    to: Point::new(100.0, 50.0),
                },
                style,
            )
        };
        let rule = line(Style::outline(Ink::Rule, Weight::Hairline));
        assert_eq!(obstacle_of(&rule, &fit, &metrics), None);
        assert_eq!(obstacle_of(&line(Style::dashed()), &fit, &metrics), None);
    }

    #[test]
    fn a_small_filled_mark_is_an_obstacle_and_a_large_fill_is_not() {
        use crate::property_illustration::Tint;
        let fit = Fit::new(Size::new(100.0, 100.0), Size::new(100.0, 100.0));
        let metrics = Metrics::new(10.0);
        let fill = Style::filled(Paint::Ink(Ink::Faint), Tint::Solid);
        let dot = Part::new(
            Primitive::Circle {
                center: Point::new(50.0, 50.0),
                radius: 0.9,
            },
            fill,
        );
        let obstacle = obstacle_of(&dot, &fit, &metrics).expect("a small dot is an obstacle");
        assert!(obstacle.crowds(rect(48.0, 48.0, 20.0, 10.0), 2.0));
        let area = Part::new(
            Primitive::Rect {
                rect: rect(10.0, 10.0, 60.0, 40.0),
            },
            fill,
        );
        assert_eq!(obstacle_of(&area, &fit, &metrics), None);
    }
}
