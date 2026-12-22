//! Group marks of one ink as one area (#4189): their washes are one fill,
//! so an overlap is not washed twice, and boxes that meet share one dashed
//! line around the area they cover. Rules: `docs/EXTENSION_API.md`,
//! "Canvas marks".

use iced::advanced::graphics::geometry::Renderer as GeometryRenderer;
use iced::widget::canvas::{self, Path, path};
use iced::{Color, Point, Rectangle, Size};
use pcb_geom::{PointNm, Polygon, UnionFind};

use super::{GROUP_LINE_PX, group_line, group_wash};

/// Units per screen px in the integer polygon engine the joined line is
/// built with (`pcb_geom`'s, whose unit is named nm): a thousandth of a px.
const UNITS_PER_PX: f64 = 1000.0;

/// A group mark's box on the screen, its ink and its corner radius.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GroupBox {
    pub(crate) rect: Rectangle,
    pub(crate) ink: Color,
    pub(crate) radius: f32,
}

/// The washes of `groups`: per ink, one fill of one path holding every box
/// of that ink. The non-zero fill covers an overlap once.
pub(crate) fn fill_group_washes<R: GeometryRenderer>(
    frame: &mut canvas::Frame<R>,
    groups: &[GroupBox],
) {
    for (ink, boxes) in by_ink(groups) {
        let path = Path::new(|p| {
            for group in &boxes {
                let (at, size) = (group.rect.position(), group.rect.size());
                p.rounded_rectangle(at, size, group.radius.into());
            }
        });
        frame.fill(&path, group_wash(ink));
    }
}

/// The dashed lines of `groups` ([`group_lines`]), all stroked here.
pub(crate) fn stroke_group_lines<R: GeometryRenderer>(
    frame: &mut canvas::Frame<R>,
    groups: &[GroupBox],
) {
    for line in group_lines(groups, frame.size()) {
        line.stroke(frame);
    }
}

/// One dashed line of group boxes: a box that meets no other box of its
/// ink keeps its own rounded line; boxes that meet get one line around the
/// area they cover together, and none inside it. `last` is the index of
/// its last box in the boxes it was built from: a canvas strokes the line
/// where it draws that box's mark, so a mark drawn between two joined boxes
/// stays under the line.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GroupLine {
    pub(crate) last: usize,
    ink: Color,
    shape: LineShape,
}

#[derive(Debug, Clone, PartialEq)]
enum LineShape {
    /// A lone box, stroked whole so its dashes keep their place as it pans.
    Lone { rect: Rectangle, radius: f32 },
    /// The rings of a joined area in screen px: outer rings and holes.
    Joined(Vec<Vec<Point>>),
}

impl GroupLine {
    pub(crate) fn stroke<R: GeometryRenderer>(&self, frame: &mut canvas::Frame<R>) {
        let path = match &self.shape {
            LineShape::Lone { rect, radius } => {
                Path::rounded_rectangle(rect.position(), rect.size(), (*radius).into())
            }
            LineShape::Joined(rings) => Path::new(|p| {
                for ring in rings {
                    trace(p, ring);
                }
            }),
        };
        frame.stroke(&path, group_line(self.ink));
    }
}

/// The dashed lines of `groups` on a canvas of `frame` px, by their first
/// box. A box wholly off the frame has no line. Only the part of a box near
/// the frame (`near_frame`) joins an area, so an area is built from what
/// shows, not from every box a pan has moved away.
pub(crate) fn group_lines(groups: &[GroupBox], frame: Size) -> Vec<GroupLine> {
    let near: Vec<Option<Rectangle>> = groups.iter().map(|g| near_frame(g, frame)).collect();
    let mut sets = UnionFind::new(groups.len());
    for (i, a) in groups.iter().enumerate() {
        for (j, b) in groups.iter().enumerate().skip(i + 1) {
            let both = near[i].zip(near[j]);
            if a.ink == b.ink && both.is_some_and(|(ra, rb)| meet(ra, rb)) {
                sets.union(i, j);
            }
        }
    }
    let joined = sets.groups();
    joined
        .into_iter()
        .filter_map(|members| line_of(groups, &near, &members))
        .collect()
}

/// The line of `members`, a set of boxes that meet (sorted indices into
/// `groups`); `None` for a lone box off the frame.
fn line_of(
    groups: &[GroupBox],
    near: &[Option<Rectangle>],
    members: &[usize],
) -> Option<GroupLine> {
    let last = *members.last()?;
    let GroupBox { rect, ink, radius } = groups[last];
    if members.len() == 1 {
        let shape = LineShape::Lone { rect, radius };
        return near[last].map(|_| GroupLine { last, ink, shape });
    }
    let shown: Vec<GroupBox> = members
        .iter()
        .filter_map(|&i| near[i].map(|rect| GroupBox { rect, ..groups[i] }))
        .collect();
    let shape = LineShape::Joined(joined_rings(&shown));
    Some(GroupLine { last, ink, shape })
}

/// `group`'s box cut to the frame grown by the box's corner radius and line
/// width, so the cut and its rounded corners stay off the frame; `None`
/// when the box lies wholly outside that.
fn near_frame(group: &GroupBox, frame: Size) -> Option<Rectangle> {
    let margin = group.radius.max(0.0) + GROUP_LINE_PX;
    let rect = group.rect;
    let (x0, y0) = (rect.x.max(-margin), rect.y.max(-margin));
    let x1 = (rect.x + rect.width).min(frame.width + margin);
    let y1 = (rect.y + rect.height).min(frame.height + margin);
    (x0 <= x1 && y0 <= y1).then(|| Rectangle::new(Point::new(x0, y0), Size::new(x1 - x0, y1 - y0)))
}

/// `groups` by ink, each ink in the order it first comes.
fn by_ink(groups: &[GroupBox]) -> Vec<(Color, Vec<GroupBox>)> {
    let mut inks: Vec<(Color, Vec<GroupBox>)> = Vec::new();
    for group in groups {
        match inks.iter_mut().find(|(ink, _)| *ink == group.ink) {
            Some((_, boxes)) => boxes.push(*group),
            None => inks.push((group.ink, vec![*group])),
        }
    }
    inks
}

/// Whether two boxes overlap or touch.
fn meet(a: Rectangle, b: Rectangle) -> bool {
    a.x <= b.x + b.width && b.x <= a.x + a.width && a.y <= b.y + b.height && b.y <= a.y + a.height
}

/// The rings of the area `groups` cover together in screen px: each part's
/// outer ring, then its holes.
fn joined_rings(groups: &[GroupBox]) -> Vec<Vec<Point>> {
    if groups.is_empty() {
        return Vec::new();
    }
    let shapes: Vec<Polygon> = groups.iter().flat_map(rounded_box).collect();
    pcb_geom::union(&shapes, &[])
        .into_iter()
        .flat_map(|part| std::iter::once(part.outer).chain(part.holes))
        .map(ring_px)
        .collect()
}

fn ring_px(ring: Vec<PointNm>) -> Vec<Point> {
    ring.into_iter().map(to_px).collect()
}

/// `group`'s box with its rounded corners as polygons: the box less the
/// radius on every side, grown back by the radius with round corners. The
/// radius is held to half the shorter side, as `Path::rounded_rectangle`
/// holds it.
fn rounded_box(group: &GroupBox) -> Vec<Polygon> {
    let rect = group.rect;
    let half = (rect.width.min(rect.height) / 2.0).max(0.0);
    let radius = group.radius.clamp(0.0, half);
    let (x0, y0) = (units(rect.x + radius), units(rect.y + radius));
    // At least one unit across, so a box that is all corners has a core.
    let x1 = units(rect.x + rect.width - radius).max(x0 + 1);
    let y1 = units(rect.y + rect.height - radius).max(y0 + 1);
    let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    let ring = corners.map(|(x, y)| PointNm::new(x, y)).to_vec();
    let core = Polygon::new(ring, Vec::new());
    let by = units(radius);
    if by < 1 {
        return vec![core];
    }
    pcb_geom::offset(&[core], by)
}

fn units(px: f32) -> i64 {
    (f64::from(px) * UNITS_PER_PX).round() as i64
}

fn to_px(p: PointNm) -> Point {
    let px = |v: i64| (v as f64 / UNITS_PER_PX) as f32;
    Point::new(px(p.x), px(p.y))
}

/// `ring` as a closed subpath of `p`.
fn trace(p: &mut path::Builder, ring: &[Point]) {
    let Some((first, rest)) = ring.split_first() else {
        return;
    };
    p.move_to(*first);
    for point in rest {
        p.line_to(*point);
    }
    p.close();
}

#[cfg(test)]
#[path = "group_area_tests.rs"]
mod tests;
