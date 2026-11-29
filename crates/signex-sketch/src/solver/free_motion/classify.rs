//! How a free motion moves (#3242, Caner 2026-11-28): from how each point
//! moves, a slide along X, Y or a line the points lie on, a turn about a
//! point the motion leaves still, or a change of size. The motions are
//! linearised, so a lone point moving across a line from a still end is the
//! line turning about that end.

use super::{MotionKind, PointMove, same};
use crate::constraint::ConstraintKind;
use crate::entity::EntityKind;
use crate::id::SketchEntityId;
use crate::sketch::SketchData;
use crate::solver::lm::SolveResult;

/// A unit-direction component this small is no component; two unit
/// directions this close to parallel (or square) are.
const DIRECTION_EPS: f64 = 1e-6;

/// What the motion of `moves` (and a radius change, `radius_changes`) is.
pub(super) fn classify(
    moves: &[PointMove],
    radius_changes: bool,
    result: &SolveResult,
    sketch: &SketchData,
) -> MotionKind {
    let Some(first) = moves.first() else {
        return MotionKind::ChangeSize;
    };
    if radius_changes {
        return MotionKind::ChangeSize;
    }
    let at = |id| position(id, result, sketch);
    if let [only] = moves
        && let Some(about) = line_pivot(only, sketch, &at)
    {
        return MotionKind::Rotate { about };
    }
    if moves
        .iter()
        .all(|m| same(m.dx, first.dx) && same(m.dy, first.dy))
    {
        return slide(first, sketch, &at);
    }
    match rigid_pivot(moves, sketch, &at) {
        Some(about) => MotionKind::Rotate { about },
        None => MotionKind::ChangeSize,
    }
}

/// Where point `id` is at the solve: its state, else the sketch (a fixed
/// or frozen point keeps its coordinates).
fn position(
    id: SketchEntityId,
    result: &SolveResult,
    sketch: &SketchData,
) -> Option<(f64, f64)> {
    if let Some(&(x, y)) = result.index.points.get(&id) {
        return Some((*result.state.get(x)?, *result.state.get(y)?));
    }
    let entity = sketch.entities.iter().find(|e| e.id == id)?;
    match entity.kind {
        EntityKind::Point { x, y } => Some((x, y)),
        _ => None,
    }
}

fn unit(dx: f64, dy: f64) -> Option<(f64, f64)> {
    let length = dx.hypot(dy);
    (length > 0.0).then(|| (dx / length, dy / length))
}

fn cross(a: (f64, f64), b: (f64, f64)) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

fn dot(a: (f64, f64), b: (f64, f64)) -> f64 {
    a.0 * b.0 + a.1 * b.1
}

/// A line's id, start and end.
type LineEnds = (SketchEntityId, SketchEntityId, SketchEntityId);

/// The lines of `sketch`.
fn lines(sketch: &SketchData) -> impl Iterator<Item = LineEnds> {
    sketch.entities.iter().filter_map(|e| match e.kind {
        EntityKind::Line { start, end } => Some((e.id, start, end)),
        _ => None,
    })
}

/// A lone point at one end of a line, moving square to it: the line turns
/// about its other end, which the motion leaves still.
fn line_pivot(
    only: &PointMove,
    sketch: &SketchData,
    at: &impl Fn(SketchEntityId) -> Option<(f64, f64)>,
) -> Option<SketchEntityId> {
    let way = unit(only.dx, only.dy)?;
    let p = at(only.entity)?;
    lines(sketch).find_map(|(_, start, end)| {
        let other = match only.entity {
            id if id == start => end,
            id if id == end => start,
            _ => return None,
        };
        let c = at(other)?;
        let along = unit(p.0 - c.0, p.1 - c.1)?;
        (dot(way, along).abs() <= DIRECTION_EPS).then_some(other)
    })
}

/// A translation of every point by `first`'s move.
fn slide(
    first: &PointMove,
    sketch: &SketchData,
    at: &impl Fn(SketchEntityId) -> Option<(f64, f64)>,
) -> MotionKind {
    let Some((dx, dy)) = unit(first.dx, first.dy) else {
        return MotionKind::ChangeSize;
    };
    if dy.abs() <= DIRECTION_EPS {
        return MotionKind::SlideX;
    }
    if dx.abs() <= DIRECTION_EPS {
        return MotionKind::SlideY;
    }
    match carrying_line(first.entity, (dx, dy), sketch, at) {
        Some(line) => MotionKind::SlideAlongLine { line },
        None => MotionKind::Slide { dx, dy },
    }
}

/// A line `point` lies on (an end of it, or a driving Point on line
/// constraint) that runs along `way`.
fn carrying_line(
    point: SketchEntityId,
    way: (f64, f64),
    sketch: &SketchData,
    at: &impl Fn(SketchEntityId) -> Option<(f64, f64)>,
) -> Option<SketchEntityId> {
    let on_line: Vec<SketchEntityId> = sketch
        .driving_constraints()
        .filter_map(|c| match c.kind {
            ConstraintKind::PointOnLine { point: p, line } if p == point => Some(line),
            _ => None,
        })
        .collect();
    lines(sketch).find_map(|(id, start, end)| {
        let carries = start == point || end == point || on_line.contains(&id);
        if !carries {
            return None;
        }
        let (a, b) = (at(start)?, at(end)?);
        let along = unit(b.0 - a.0, b.1 - a.1)?;
        (cross(way, along).abs() <= DIRECTION_EPS).then_some(id)
    })
}

/// A point the motion leaves still about which every move is one turn: the
/// other ends of the moved points' lines first, then every other point in
/// sketch order.
fn rigid_pivot(
    moves: &[PointMove],
    sketch: &SketchData,
    at: &impl Fn(SketchEntityId) -> Option<(f64, f64)>,
) -> Option<SketchEntityId> {
    let moved = |id: SketchEntityId| moves.iter().any(|m| m.entity == id);
    let partners = lines(sketch).filter_map(|(_, start, end)| {
        match (moved(start), moved(end)) {
            (true, false) => Some(end),
            (false, true) => Some(start),
            _ => None,
        }
    });
    let points = sketch.entities.iter().filter_map(|e| match e.kind {
        EntityKind::Point { .. } if !moved(e.id) => Some(e.id),
        _ => None,
    });
    partners
        .chain(points)
        .find(|&c| at(c).is_some_and(|c| turns_about(moves, c, at)))
}

/// Whether every move of `moves` is one turn about `c`: each move is
/// `omega` times its point's offset from `c` turned a quarter.
fn turns_about(
    moves: &[PointMove],
    c: (f64, f64),
    at: &impl Fn(SketchEntityId) -> Option<(f64, f64)>,
) -> bool {
    let offset = |m: &PointMove| at(m.entity).map(|p| (p.0 - c.0, p.1 - c.1));
    let Some(first) = moves.first() else {
        return false;
    };
    let Some(v0) = offset(first) else {
        return false;
    };
    let reach = dot(v0, v0);
    if reach <= DIRECTION_EPS {
        return false;
    }
    let omega = cross(v0, (first.dx, first.dy)) / reach;
    if omega.abs() <= DIRECTION_EPS {
        return false;
    }
    moves.iter().all(|m| {
        offset(m).is_some_and(|v| {
            let (ex, ey) = (-omega * v.1, omega * v.0);
            let tol = DIRECTION_EPS * (1.0 + m.dx.hypot(m.dy));
            (m.dx - ex).abs() <= tol && (m.dy - ey).abs() <= tol
        })
    })
}
