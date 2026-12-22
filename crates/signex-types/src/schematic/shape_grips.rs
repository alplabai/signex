//! The resize grips of the graphic shapes (#4142): where each grip of a
//! rectangle, round rectangle, circle, ellipse, arc or polygon sits, and the
//! shape a drag of one leaves. The cursor point a drag hands in is already
//! snapped; a length it sets (a side, a radius) steps on the grid and is
//! never below one step. Rules: `docs/DECISIONS.md`, 2026-12-20.

use std::f64::consts::TAU;

use super::{
    CurveShape, GRID_MM, Point, SchDrawing, angle_deg, circumcircle, max_corner_radius,
    point_on_ellipse,
};

mod keepout;
mod regions;

/// Where a box grip sits on one axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxSide {
    Min,
    Mid,
    Max,
}

/// One resize grip of a shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeGrip {
    /// A box corner, or an edge middle when one side is `Mid`; the opposite
    /// corner or edge stays.
    Box(BoxSide, BoxSide),
    /// A round rectangle's corner radius.
    CornerRadius,
    /// A circle's, arc's or pie's radius; the centre stays.
    Radius,
    /// An ellipse's X radius.
    RadiusX,
    /// An ellipse's Y radius.
    RadiusY,
    /// An arc's start; the centre, radius and end stay.
    Start,
    /// An arc's end; the centre, radius and start stay.
    End,
    /// A polygon vertex, by index.
    Vertex(usize),
}

/// The eight box grips: corners first, then edge middles.
const BOX_GRIPS: [(BoxSide, BoxSide); 8] = [
    (BoxSide::Min, BoxSide::Min),
    (BoxSide::Max, BoxSide::Min),
    (BoxSide::Max, BoxSide::Max),
    (BoxSide::Min, BoxSide::Max),
    (BoxSide::Mid, BoxSide::Min),
    (BoxSide::Max, BoxSide::Mid),
    (BoxSide::Mid, BoxSide::Max),
    (BoxSide::Min, BoxSide::Mid),
];

/// Two points closer than this are one vertex.
const SAME_VERTEX_MM: f64 = 1e-9;

impl SchDrawing {
    /// Each resize grip of the drawing and where it sits; none for a kind
    /// without grips here.
    pub fn grips(&self) -> Vec<(ShapeGrip, Point)> {
        match self {
            Self::Rect { start, end, .. } => box_grips(*start, *end),
            Self::Circle { center, radius, .. } => {
                vec![(ShapeGrip::Radius, Point::new(center.x + radius, center.y))]
            }
            Self::Arc {
                start, mid, end, ..
            } => vec![
                (ShapeGrip::Start, *start),
                (ShapeGrip::End, *end),
                (ShapeGrip::Radius, *mid),
            ],
            Self::Polyline { points, .. } => (points.iter().enumerate())
                .map(|(i, p)| (ShapeGrip::Vertex(i), *p))
                .collect(),
            Self::Curve(curve) => curve.shape.grips(),
            _ => Vec::new(),
        }
    }

    /// The drawing with `grip` dragged to `to`, lengths on a grid of
    /// `grid_mm` (none at zero). A drag that would leave no shape leaves the
    /// drawing as it was.
    pub fn resized_by_grip(&self, grip: ShapeGrip, to: Point, grid_mm: f64) -> Self {
        let mut out = self.clone();
        match &mut out {
            Self::Rect { start, end, .. } => {
                (*start, *end) = resized_box(*start, *end, grip, to, grid_mm);
            }
            Self::Circle { center, radius, .. } if grip == ShapeGrip::Radius => {
                *radius = snapped_length(distance(*center, to), grid_mm);
            }
            Self::Arc {
                start, mid, end, ..
            } => {
                [*start, *mid, *end] = resized_arc([*start, *mid, *end], grip, to, grid_mm);
            }
            Self::Polyline { points, .. } => moved_vertex(points, grip, to),
            Self::Curve(curve) => curve.shape = curve.shape.resized_by_grip(grip, to, grid_mm),
            _ => {}
        }
        out
    }
}

impl CurveShape {
    /// Each resize grip of the shape and where it sits.
    pub fn grips(&self) -> Vec<(ShapeGrip, Point)> {
        match *self {
            Self::Ellipse {
                center,
                radius_x,
                radius_y,
            } => axis_grips(center, radius_x, radius_y),
            Self::EllipticalArc {
                center,
                radius_x,
                radius_y,
                start_deg,
                end_deg,
            } => {
                let mut grips = axis_grips(center, radius_x, radius_y);
                grips.extend(angle_grips(center, radius_x, radius_y, start_deg, end_deg));
                grips
            }
            Self::RoundRect {
                from,
                to,
                corner_radius,
            } => {
                let mut grips = box_grips(from, to);
                grips.push((
                    ShapeGrip::CornerRadius,
                    corner_radius_point(from, to, corner_radius),
                ));
                grips
            }
            Self::Pie {
                center,
                radius,
                start_deg,
                end_deg,
            } => {
                let half = start_deg + (end_deg - start_deg).rem_euclid(360.0) / 2.0;
                let mut grips = vec![(
                    ShapeGrip::Radius,
                    point_on_ellipse(center, radius, radius, half),
                )];
                grips.extend(angle_grips(center, radius, radius, start_deg, end_deg));
                grips
            }
        }
    }

    /// The shape with `grip` dragged to `to`; see
    /// [`SchDrawing::resized_by_grip`].
    pub fn resized_by_grip(&self, grip: ShapeGrip, to: Point, grid_mm: f64) -> Self {
        let mut out = *self;
        match &mut out {
            Self::Ellipse {
                center,
                radius_x,
                radius_y,
            } => resize_axes(*center, radius_x, radius_y, grip, to, grid_mm),
            Self::EllipticalArc {
                center,
                radius_x,
                radius_y,
                start_deg,
                end_deg,
            } => {
                resize_axes(*center, radius_x, radius_y, grip, to, grid_mm);
                turn_ends(*center, start_deg, end_deg, grip, to);
            }
            Self::RoundRect {
                from,
                to: corner,
                corner_radius,
            } => resize_round_rect(from, corner, corner_radius, grip, to, grid_mm),
            Self::Pie {
                center,
                radius,
                start_deg,
                end_deg,
            } => {
                if grip == ShapeGrip::Radius {
                    *radius = snapped_length(distance(*center, to), grid_mm);
                }
                turn_ends(*center, start_deg, end_deg, grip, to);
            }
        }
        out
    }
}

/// The shortest side or radius a grip leaves: one grid step, or one coarse
/// step with snapping off.
fn min_step(grid_mm: f64) -> f64 {
    if grid_mm > 0.0 { grid_mm } else { GRID_MM }
}

/// `length` rounded to `grid_mm` (none at zero), at least one step.
fn snapped_length(length: f64, grid_mm: f64) -> f64 {
    let rounded = if grid_mm > 0.0 {
        (length / grid_mm).round() * grid_mm
    } else {
        length
    };
    rounded.max(min_step(grid_mm))
}

fn distance(a: Point, b: Point) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
}

fn side_value(lo: f64, hi: f64, side: BoxSide) -> f64 {
    match side {
        BoxSide::Min => lo,
        BoxSide::Mid => (lo + hi) / 2.0,
        BoxSide::Max => hi,
    }
}

/// The box grips of the box with the corners `a` and `b`.
fn box_grips(a: Point, b: Point) -> Vec<(ShapeGrip, Point)> {
    let (x0, x1) = (a.x.min(b.x), a.x.max(b.x));
    let (y0, y1) = (a.y.min(b.y), a.y.max(b.y));
    BOX_GRIPS
        .into_iter()
        .map(|(sx, sy)| {
            let p = Point::new(side_value(x0, x1, sx), side_value(y0, y1, sy));
            (ShapeGrip::Box(sx, sy), p)
        })
        .collect()
}

/// The span `lo..hi` with its `side` end moved to `to`, stopping one step
/// short of the other end so the box never turns inside out.
fn resized_span(lo: f64, hi: f64, side: BoxSide, to: f64, min: f64) -> (f64, f64) {
    match side {
        BoxSide::Min => (to.min(hi - min), hi),
        BoxSide::Max => (lo, to.max(lo + min)),
        BoxSide::Mid => (lo, hi),
    }
}

/// One axis of a box stored as two corners `a`, `b`, set to `lo..hi` with
/// the lower end kept on the corner that held it.
fn put_span(a: f64, b: f64, (lo, hi): (f64, f64)) -> (f64, f64) {
    if a <= b { (lo, hi) } else { (hi, lo) }
}

/// The box `a`, `b` with the box grip `grip` dragged to `to`.
fn resized_box(a: Point, b: Point, grip: ShapeGrip, to: Point, grid_mm: f64) -> (Point, Point) {
    let ShapeGrip::Box(sx, sy) = grip else {
        return (a, b);
    };
    let min = min_step(grid_mm);
    let x = resized_span(a.x.min(b.x), a.x.max(b.x), sx, to.x, min);
    let y = resized_span(a.y.min(b.y), a.y.max(b.y), sy, to.y, min);
    let (ax, bx) = put_span(a.x, b.x, x);
    let (ay, by) = put_span(a.y, b.y, y);
    (Point::new(ax, ay), Point::new(bx, by))
}

/// Where a round rectangle's radius grip sits: on the maximum-Y edge, where
/// the minimum-X corner's arc meets it.
fn corner_radius_point(from: Point, to: Point, radius: f64) -> Point {
    Point::new(from.x.min(to.x) + radius, from.y.max(to.y))
}

fn resize_round_rect(
    from: &mut Point,
    to: &mut Point,
    radius: &mut f64,
    grip: ShapeGrip,
    at: Point,
    grid_mm: f64,
) {
    if grip == ShapeGrip::CornerRadius {
        let reach = at.x - from.x.min(to.x);
        *radius = reach.clamp(0.0, max_corner_radius(*from, *to));
        return;
    }
    (*from, *to) = resized_box(*from, *to, grip, at, grid_mm);
    *radius = radius.clamp(0.0, max_corner_radius(*from, *to));
}

fn axis_grips(center: Point, radius_x: f64, radius_y: f64) -> Vec<(ShapeGrip, Point)> {
    vec![
        (
            ShapeGrip::RadiusX,
            Point::new(center.x + radius_x, center.y),
        ),
        (
            ShapeGrip::RadiusY,
            Point::new(center.x, center.y + radius_y),
        ),
    ]
}

fn resize_axes(
    center: Point,
    radius_x: &mut f64,
    radius_y: &mut f64,
    grip: ShapeGrip,
    to: Point,
    grid_mm: f64,
) {
    match grip {
        ShapeGrip::RadiusX => *radius_x = snapped_length((to.x - center.x).abs(), grid_mm),
        ShapeGrip::RadiusY => *radius_y = snapped_length((to.y - center.y).abs(), grid_mm),
        _ => {}
    }
}

fn angle_grips(
    center: Point,
    radius_x: f64,
    radius_y: f64,
    start_deg: f64,
    end_deg: f64,
) -> [(ShapeGrip, Point); 2] {
    [
        (
            ShapeGrip::Start,
            point_on_ellipse(center, radius_x, radius_y, start_deg),
        ),
        (
            ShapeGrip::End,
            point_on_ellipse(center, radius_x, radius_y, end_deg),
        ),
    ]
}

/// Turn a curve's start or end toward `to`; an end on the other one would
/// sweep nothing, so it stays.
fn turn_ends(center: Point, start_deg: &mut f64, end_deg: &mut f64, grip: ShapeGrip, to: Point) {
    let deg = angle_deg(center, to);
    let (moved, other) = match grip {
        ShapeGrip::Start => (start_deg, *end_deg),
        ShapeGrip::End => (end_deg, *start_deg),
        _ => return,
    };
    if (deg - other).rem_euclid(360.0) != 0.0 {
        *moved = deg;
    }
}

/// A vertex dragged to `to`; one landing on a neighbour stays.
fn moved_vertex(points: &mut [Point], grip: ShapeGrip, to: Point) {
    let ShapeGrip::Vertex(i) = grip else {
        return;
    };
    if i >= points.len() {
        return;
    }
    let n = points.len();
    let neighbours = [(i + n - 1) % n, (i + 1) % n];
    let on_neighbour = neighbours
        .into_iter()
        .filter(|&j| j != i)
        .any(|j| distance(points[j], to) <= SAME_VERTEX_MM);
    if !on_neighbour {
        points[i] = to;
    }
}

/// A three-point arc as centre, radius, start angle and signed sweep
/// (radians, positive counter-clockwise).
struct ArcSweep {
    center: Point,
    start: f64,
    sweep: f64,
}

impl ArcSweep {
    fn of([start, mid, end]: [Point; 3]) -> Option<(Self, f64)> {
        let (cx, cy, radius) = circumcircle(start, mid, end)?;
        let angle = |p: Point| (p.y - cy).atan2(p.x - cx);
        let (s, m, e) = (angle(start), angle(mid), angle(end));
        let to_end = (e - s).rem_euclid(TAU);
        let to_mid = (m - s).rem_euclid(TAU);
        let sweep = if to_mid <= to_end {
            to_end
        } else {
            to_end - TAU
        };
        let center = Point::new(cx, cy);
        Some((
            Self {
                center,
                start: s,
                sweep,
            },
            radius,
        ))
    }

    /// The sweep from `start` to `end` in this arc's direction; `None` when
    /// it sweeps nothing.
    fn sweep_between(&self, start: f64, end: f64) -> Option<f64> {
        let ccw = (end - start).rem_euclid(TAU);
        if ccw < 1e-9 || TAU - ccw < 1e-9 {
            return None;
        }
        Some(if self.sweep >= 0.0 { ccw } else { ccw - TAU })
    }

    fn point_at(&self, radius: f64, angle: f64) -> Point {
        Point::new(
            self.center.x + radius * angle.cos(),
            self.center.y + radius * angle.sin(),
        )
    }
}

/// The arc `points` (start, mid, end) with `grip` dragged to `to`: the
/// radius scales every point from the centre; an end turns to the cursor's
/// direction with the other end kept and the mid point halfway between.
fn resized_arc(points: [Point; 3], grip: ShapeGrip, to: Point, grid_mm: f64) -> [Point; 3] {
    let Some((arc, radius)) = ArcSweep::of(points) else {
        return points;
    };
    let c = arc.center;
    let turned = (to.y - c.y).atan2(to.x - c.x);
    let end = arc.start + arc.sweep;
    match grip {
        ShapeGrip::Radius => {
            let k = snapped_length(distance(c, to), grid_mm) / radius;
            points.map(|p| Point::new(c.x + (p.x - c.x) * k, c.y + (p.y - c.y) * k))
        }
        ShapeGrip::Start => match arc.sweep_between(turned, end) {
            Some(sweep) => [
                arc.point_at(radius, turned),
                arc.point_at(radius, turned + sweep / 2.0),
                points[2],
            ],
            None => points,
        },
        ShapeGrip::End => match arc.sweep_between(arc.start, turned) {
            Some(sweep) => [
                points[0],
                arc.point_at(radius, arc.start + sweep / 2.0),
                arc.point_at(radius, turned),
            ],
            None => points,
        },
        _ => points,
    }
}
