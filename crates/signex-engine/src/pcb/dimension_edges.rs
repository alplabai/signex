//! The straight edges an angular dimension measures (#2906): tracks and
//! drawn lines, a board-edge line among them. Where the two edges cross is
//! the dimension's vertex; when either moves, the board engine puts the
//! vertex back where they cross, keeping each arm's length and the quarter
//! the arc sits in (`dimension_refit`). See docs/PCB_TOOLS.md, "Dimension
//! kinds".

use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_dimension::LinearDimension;
use signex_types::pcb_dimension_kind::{DimensionKind, RADIAL_FIT_TOLERANCE_MM};
use signex_types::pcb_graphic::BoardGraphicKind;
use uuid::Uuid;

/// Below this sine of the angle between them (about 0.1°) two edges count
/// as parallel: their crossing would lie far off the board, so a placement
/// refuses them and a refit leaves the dimension where it is.
pub const PARALLEL_SINE: f64 = 1.7e-3;

/// A straight piece of the board an angular dimension can measure.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeasuredLine {
    /// The track's or the board drawing's uuid.
    pub uuid: Uuid,
    pub start: Point,
    pub end: Point,
}

impl MeasuredLine {
    /// The unit direction from `start` to `end`; `None` for a line of no
    /// length or with a number that is not finite.
    pub fn direction(&self) -> Option<Point> {
        let (dx, dy) = (self.end.x - self.start.x, self.end.y - self.start.y);
        let length = dx.hypot(dy);
        (length.is_finite() && length > 0.0).then(|| Point::new(dx / length, dy / length))
    }

    /// How far `at` is from the piece between the two ends, in mm.
    pub fn distance(&self, at: Point) -> f64 {
        let (dx, dy) = (self.end.x - self.start.x, self.end.y - self.start.y);
        let squared = dx * dx + dy * dy;
        let along = if squared > 0.0 {
            (((at.x - self.start.x) * dx + (at.y - self.start.y) * dy) / squared).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let (fx, fy) = (self.start.x + along * dx, self.start.y + along * dy);
        (at.x - fx).hypot(at.y - fy)
    }
}

/// Every straight piece of `board` an angular dimension can measure: the
/// tracks, and the board drawings that are lines (a board-edge line is
/// one, on the board-edge layer). A piece of no length is left out.
pub fn board_lines(board: &PcbBoard) -> impl Iterator<Item = MeasuredLine> + '_ {
    let tracks = board.segments.iter().map(|track| MeasuredLine {
        uuid: track.uuid,
        start: track.start,
        end: track.end,
    });
    let drawn = board.graphics.iter().filter_map(|graphic| {
        if !matches!(graphic.kind()?, BoardGraphicKind::Line) {
            return None;
        }
        Some(MeasuredLine {
            uuid: graphic.uuid,
            start: graphic.start?,
            end: graphic.end?,
        })
    });
    tracks
        .chain(drawn)
        .filter(|line| line.direction().is_some())
}

/// The straight piece `uuid` names on `board`.
pub fn line_by_id(board: &PcbBoard, uuid: Uuid) -> Option<MeasuredLine> {
    board_lines(board).find(|line| line.uuid == uuid)
}

/// The straight piece of `board` nearest `at`, when it is within `reach`
/// mm of it.
pub fn line_near(board: &PcbBoard, at: Point, reach: f64) -> Option<MeasuredLine> {
    board_lines(board)
        .map(|line| (line.distance(at), line))
        .filter(|(distance, _)| *distance <= reach)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, line)| line)
}

/// Where the lines through `a` and through `b` cross; `None` when they are
/// parallel.
pub fn crossing(a: &MeasuredLine, b: &MeasuredLine) -> Option<Point> {
    let (da, db) = (a.direction()?, b.direction()?);
    let sine = da.x * db.y - da.y * db.x;
    if sine.abs() < PARALLEL_SINE {
        return None;
    }
    let (wx, wy) = (b.start.x - a.start.x, b.start.y - a.start.y);
    let along = (wx * db.y - wy * db.x) / sine;
    Some(Point::new(
        a.start.x + along * da.x,
        a.start.y + along * da.y,
    ))
}

/// 1 or -1: the side of zero `v` is on, zero counted positive.
fn sign(v: f64) -> f64 {
    if v < 0.0 { -1.0 } else { 1.0 }
}

/// `from` moved `length` along `direction` turned by `side` (1 or -1).
fn arm(from: Point, direction: Point, side: f64, length: f64) -> Point {
    Point::new(
        from.x + direction.x * side * length,
        from.y + direction.y * side * length,
    )
}

/// The vertex, `start` and `end` of an angular dimension on `first` and
/// `second` whose arc passes as far from the vertex as `toward`, in the
/// one of the four angles the lines make that holds `toward`; `None` when
/// the lines are parallel or `toward` is the vertex.
pub fn angular_points(
    first: &MeasuredLine,
    second: &MeasuredLine,
    toward: Point,
) -> Option<(Point, Point, Point)> {
    let vertex = crossing(first, second)?;
    let (d1, d2) = (first.direction()?, second.direction()?);
    let (qx, qy) = (toward.x - vertex.x, toward.y - vertex.y);
    let radius = qx.hypot(qy);
    if !(radius.is_finite() && radius > 0.0) {
        return None;
    }
    // `toward` from the vertex as so much of `d1` and so much of `d2`: the
    // signs pick the angle it is in.
    let sine = d1.x * d2.y - d1.y * d2.x;
    let of_first = (qx * d2.y - qy * d2.x) / sine;
    let of_second = (d1.x * qy - d1.y * qx) / sine;
    Some((
        vertex,
        arm(vertex, d1, sign(of_first), radius),
        arm(vertex, d2, sign(of_second), radius),
    ))
}

/// Whether `a` and `b` are the same point within
/// [`RADIAL_FIT_TOLERANCE_MM`] (a reload rounds to nm).
fn same(a: Point, b: Point) -> bool {
    (a.x - b.x).hypot(a.y - b.y) <= RADIAL_FIT_TOLERANCE_MM
}

/// This angular dimension put back where `first` and `second` cross, each
/// arm keeping its length and its side of the vertex; `None` for another
/// kind, one with no vertex, edges that are now parallel, or one already
/// on them.
pub fn refit_angular(
    dimension: &LinearDimension,
    first: &MeasuredLine,
    second: &MeasuredLine,
) -> Option<LinearDimension> {
    if dimension.effective_kind() != Some(DimensionKind::Angular) {
        return None;
    }
    let old = dimension.vertex?;
    let vertex = crossing(first, second)?;
    let (d1, d2) = (first.direction()?, second.direction()?);
    let rebuilt = |at: Point, direction: Point| {
        let (dx, dy) = (at.x - old.x, at.y - old.y);
        let side = sign(dx * direction.x + dy * direction.y);
        arm(vertex, direction, side, dx.hypot(dy))
    };
    let start = rebuilt(dimension.start, d1);
    let end = rebuilt(dimension.end, d2);
    if same(vertex, old) && same(start, dimension.start) && same(end, dimension.end) {
        return None;
    }
    let mut fitted = dimension.clone();
    fitted.vertex = Some(vertex);
    fitted.start = start;
    fitted.end = end;
    Some(fitted)
}

#[cfg(test)]
#[path = "dimension_edges_tests.rs"]
mod tests;
