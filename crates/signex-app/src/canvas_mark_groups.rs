//! Group marks as joined areas (#4189): the group boxes of one ink that
//! meet are one area, washed once and outlined once around the whole, and
//! the washes are drawn apart from the rest of the marks, so a canvas can
//! put them under its drawing. Pure geometry in screen px.

use iced::widget::canvas::{self, Path};
use iced::{Color, Point, Rectangle};
use pcb_geom::{PointNm, Polygon};

use crate::canvas_marks::{ScreenMark, group_line, group_wash};

/// The group boxes of one ink that meet, and the outline around them.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GroupArea {
    pub(crate) ink: Color,
    /// Each box and its corner radius.
    pub(crate) boxes: Vec<(Rectangle, f32)>,
    /// The joined outline's rings (outer, then any holes), when the area
    /// holds more than one box; a lone box is outlined as its rounded box.
    pub(crate) rings: Vec<Vec<Point>>,
}

/// The group marks of `marks` as areas: boxes of one ink that overlap are
/// one area, in the order each area's first box comes; boxes of different
/// inks never join.
pub(crate) fn group_areas(marks: &[ScreenMark]) -> Vec<GroupArea> {
    let mut areas = grouped_boxes(marks);
    for area in &mut areas {
        if area.boxes.len() > 1 {
            area.rings = joined_rings(&area.boxes);
        }
    }
    areas
}

/// [`group_areas`] without the joined outlines, for the wash, which fills
/// the boxes themselves and so needs no union.
fn grouped_boxes(marks: &[ScreenMark]) -> Vec<GroupArea> {
    let mut areas: Vec<GroupArea> = Vec::new();
    for (rect, ink, radius) in group_boxes(marks) {
        let meets = |area: &GroupArea| {
            area.ink == ink && area.boxes.iter().any(|(other, _)| touches(other, &rect))
        };
        let joined: Vec<usize> = (0..areas.len()).filter(|&i| meets(&areas[i])).collect();
        let mut area = GroupArea {
            ink,
            boxes: vec![(rect, radius)],
            rings: Vec::new(),
        };
        // A box can join several areas: they become one, at the first's place.
        for &index in joined.iter().rev() {
            let mut earlier = areas.remove(index);
            earlier.boxes.append(&mut area.boxes);
            area.boxes = earlier.boxes;
        }
        let at = joined.first().copied().unwrap_or(areas.len());
        areas.insert(at, area);
    }
    areas
}

/// Every group mark's box, ink and radius, in order.
fn group_boxes(marks: &[ScreenMark]) -> impl Iterator<Item = (Rectangle, Color, f32)> + '_ {
    marks.iter().filter_map(|mark| match mark {
        ScreenMark::Group { rect, ink, radius } => Some((*rect, *ink, *radius)),
        _ => None,
    })
}

/// Whether two boxes share any point.
fn touches(a: &Rectangle, b: &Rectangle) -> bool {
    a.x <= b.x + b.width && b.x <= a.x + a.width && a.y <= b.y + b.height && b.y <= a.y + a.height
}

/// Screen px to the integer units the union runs in: a thousandth of a px.
/// The union is the board geometry's, so these ride in its `PointNm`, which
/// here holds thousandths of a px, not nanometres.
const UNITS_PER_PX: f32 = 1000.0;

/// Segments each rounded corner is drawn with in a joined outline.
const CORNER_SEGMENTS: usize = 8;

/// The outline rings of the union of `boxes`, each a rounded box.
fn joined_rings(boxes: &[(Rectangle, f32)]) -> Vec<Vec<Point>> {
    let polygons: Vec<Polygon> = boxes
        .iter()
        .map(|(rect, radius)| Polygon::new(rounded_ring(*rect, *radius), Vec::new()))
        .collect();
    let mut rings = Vec::new();
    for piece in pcb_geom::union(&polygons, &[]) {
        rings.push(to_px(&piece.outer));
        rings.extend(piece.holes.iter().map(Vec::as_slice).map(to_px));
    }
    rings
}

/// A ring of the union's integer units back in screen px.
fn to_px(ring: &[PointNm]) -> Vec<Point> {
    ring.iter()
        .map(|p| Point::new(p.x as f32 / UNITS_PER_PX, p.y as f32 / UNITS_PER_PX))
        .collect()
}

/// `rect` with corners of `radius` (clamped as a rounded box clamps it) as a
/// ring of integer points, its corners as arcs of [`CORNER_SEGMENTS`].
fn rounded_ring(rect: Rectangle, radius: f32) -> Vec<PointNm> {
    let r = radius.min(rect.width / 2.0).min(rect.height / 2.0).max(0.0);
    let (x0, y0) = (rect.x + r, rect.y + r);
    let (x1, y1) = (rect.x + rect.width - r, rect.y + rect.height - r);
    // Corner centres and the angle each corner's arc starts at, clockwise on
    // the screen (y down): top right, bottom right, bottom left, top left.
    let corners = [
        (x1, y0, -90.0_f32),
        (x1, y1, 0.0),
        (x0, y1, 90.0),
        (x0, y0, 180.0),
    ];
    let unit = |v: f32| (v * UNITS_PER_PX).round() as i64;
    let mut ring = Vec::with_capacity(4 * (CORNER_SEGMENTS + 1));
    for (cx, cy, start) in corners {
        for step in 0..=CORNER_SEGMENTS {
            let angle = (start + 90.0 * step as f32 / CORNER_SEGMENTS as f32).to_radians();
            let point = PointNm::new(unit(cx + r * angle.cos()), unit(cy + r * angle.sin()));
            if ring.last() != Some(&point) {
                ring.push(point);
            }
        }
    }
    ring
}

/// Wash every group area of `marks` once: one fill of all its boxes, so
/// where boxes overlap the wash is not laid twice. A canvas draws this
/// under its drawing.
pub(crate) fn draw_group_washes<R: iced::advanced::graphics::geometry::Renderer>(
    frame: &mut canvas::Frame<R>,
    marks: &[ScreenMark],
) {
    for area in grouped_boxes(marks) {
        let path = Path::new(|builder| {
            for (rect, radius) in &area.boxes {
                builder.rounded_rectangle(rect.position(), rect.size(), (*radius).into());
            }
        });
        frame.fill(&path, group_wash(area.ink));
    }
}

/// Outline every group area of `marks` once: a lone box as its rounded box,
/// joined boxes as the rings around them, so no line runs inside an area.
pub(crate) fn draw_group_outlines<R: iced::advanced::graphics::geometry::Renderer>(
    frame: &mut canvas::Frame<R>,
    marks: &[ScreenMark],
) {
    for area in group_areas(marks) {
        let path = match (area.boxes.as_slice(), area.rings.is_empty()) {
            ([(rect, radius)], _) => {
                Path::rounded_rectangle(rect.position(), rect.size(), (*radius).into())
            }
            (_, false) => Path::new(|builder| {
                for ring in &area.rings {
                    let mut points = ring.iter();
                    if let Some(first) = points.next() {
                        builder.move_to(*first);
                        points.for_each(|point| builder.line_to(*point));
                        builder.close();
                    }
                }
            }),
            _ => continue,
        };
        frame.stroke(&path, group_line(area.ink));
    }
}

#[cfg(test)]
#[path = "canvas_mark_groups_tests.rs"]
mod tests;
