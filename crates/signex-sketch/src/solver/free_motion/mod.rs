//! The free motions a solve leaves (mockup row 179): the null space of the
//! constraint Jacobian at the solved state, one basis motion per free state
//! variable, read as the points and radii each one moves. The Properties DOF
//! card counts them and lists each with a Show.
//!
//! The basis comes from the reduced row echelon form of the Jacobian with
//! partial pivoting: each free column gives the motion that moves that
//! variable by one and the pivot variables with it. The motions are
//! linearised at the solved state, as the canvas's DOF arrows are. The row
//! reduction only lists motions: the DOF colours keep the QR rank of
//! [`crate::solver::dof`], so on a near-dependent constraint set the card can
//! list a motion the colours leave Full. Each motion keeps how each point
//! moves and is classified (`classify`) as a slide along X, Y or a line, a
//! turn about a point, or a change of size (#3242). Derived from first
//! principles; no third-party numerical source consulted.

use std::collections::HashSet;

use crate::id::SketchEntityId;
use crate::sketch::SketchData;
use crate::solver::dof::RANK_TOL;
use crate::solver::lm::SolveResult;

mod classify;

/// A component of a basis motion at or below this moves nothing.
const MOVE_EPS: f64 = 1e-9;

/// How a free motion moves what it moves (#3242, Caner 2026-11-28).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MotionKind {
    /// Every point it moves goes the same way along X.
    SlideX,
    /// Every point it moves goes the same way along Y.
    SlideY,
    /// Its points go the same way along `line`, a line they lie on (as an
    /// end, or through a Point on line constraint).
    SlideAlongLine { line: SketchEntityId },
    /// Its points go the same way along the unit direction `(dx, dy)`,
    /// which is neither an axis nor a line they lie on.
    Slide { dx: f64, dy: f64 },
    /// A turn about `about`, a point the motion does not move.
    Rotate { about: SketchEntityId },
    /// A radius change, or a stretch that is no slide and no turn.
    ChangeSize,
}

/// How one point moves in a free motion: the basis motion's components on
/// its X and Y state variables.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointMove {
    pub entity: SketchEntityId,
    pub dx: f64,
    pub dy: f64,
}

/// One free motion of a solved sketch: one degree of freedom.
#[derive(Debug, Clone, PartialEq)]
pub struct FreeMotion {
    /// The entities it moves: points, and circles whose radius changes, in
    /// state order.
    pub entities: Vec<SketchEntityId>,
    /// How each point it moves goes, in the order of `entities`.
    pub moves: Vec<PointMove>,
    pub kind: MotionKind,
}

/// The free degrees of freedom of a solve and the motions they are.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FreeMotions {
    /// The motions' count: one degree of freedom each.
    pub dof: usize,
    pub motions: Vec<FreeMotion>,
}

/// What one state variable is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Axis {
    X,
    Y,
    Radius,
}

/// The free motions of `result` of `sketch`, from `jacobian` taken at its
/// state. Points no residual reads
/// ([`crate::solver::state::EntityIndex::frozen`]) slide along X and along
/// Y and come last, in sketch order.
pub fn free_motions(
    result: &SolveResult,
    jacobian: &[Vec<f64>],
    sketch: &SketchData,
) -> FreeMotions {
    let n = result.state.len();
    let owners = owners(result);
    let mut motions: Vec<FreeMotion> = null_space(jacobian, n)
        .iter()
        .filter_map(|v| motion(v, &owners, result, sketch))
        .collect();
    let mut frozen: Vec<SketchEntityId> = result.index.frozen.iter().copied().collect();
    frozen.sort_by_key(|id| result.index.slots.get(id).copied().unwrap_or(usize::MAX));
    for id in frozen {
        for (dx, dy) in [(1.0, 0.0), (0.0, 1.0)] {
            let moves = vec![PointMove { entity: id, dx, dy }];
            let kind = classify::classify(&moves, false, result, sketch);
            motions.push(FreeMotion {
                entities: vec![id],
                moves,
                kind,
            });
        }
    }
    FreeMotions {
        dof: motions.len(),
        motions,
    }
}

/// The numerical rank of the `m × n` `jacobian`: its pivot count under
/// [`RANK_TOL`], the count the free motions leave. The DOF colours read the
/// QR rank instead.
pub fn rank(jacobian: &[Vec<f64>], n: usize) -> usize {
    n - null_space(jacobian, n).len()
}

/// The entity and axis of each state variable.
fn owners(result: &SolveResult) -> Vec<Option<(SketchEntityId, Axis)>> {
    let mut owners = vec![None; result.state.len()];
    let mut set = |column: usize, owner| {
        if let Some(slot) = owners.get_mut(column) {
            *slot = Some(owner);
        }
    };
    for (&id, &(x, y)) in &result.index.points {
        set(x, (id, Axis::X));
        set(y, (id, Axis::Y));
    }
    for (&id, &column) in &result.index.radii {
        set(column, (id, Axis::Radius));
    }
    owners
}

/// One null-space vector of the `m × n` `jacobian` per free column, from
/// its reduced row echelon form. A Jacobian without rows leaves every
/// column free; a row of another width is left out. A pivot must exceed
/// [`RANK_TOL`], the absolute threshold of the DOF analysis.
fn null_space(jacobian: &[Vec<f64>], n: usize) -> Vec<Vec<f64>> {
    let mut rows: Vec<Vec<f64>> = jacobian.iter().filter(|r| r.len() == n).cloned().collect();
    let tol = RANK_TOL;
    let mut pivots: Vec<usize> = Vec::new();
    for column in 0..n {
        let r = pivots.len();
        if r == rows.len() {
            break;
        }
        let best = (r..rows.len())
            .max_by(|&a, &b| rows[a][column].abs().total_cmp(&rows[b][column].abs()));
        let Some(best) = best.filter(|&p| rows[p][column].abs() > tol) else {
            continue;
        };
        rows.swap(r, best);
        let lead = rows[r][column];
        rows[r].iter_mut().for_each(|v| *v /= lead);
        let pivot = rows[r].clone();
        for (i, row) in rows.iter_mut().enumerate() {
            let factor = row[column];
            if i == r || factor == 0.0 {
                continue;
            }
            row.iter_mut()
                .zip(&pivot)
                .for_each(|(v, p)| *v -= factor * p);
        }
        pivots.push(column);
    }
    let pivot_set: HashSet<usize> = pivots.iter().copied().collect();
    (0..n)
        .filter(|column| !pivot_set.contains(column))
        .map(|free| {
            let mut v = vec![0.0; n];
            v[free] = 1.0;
            for (row, &column) in pivots.iter().enumerate() {
                v[column] = -rows[row][free];
            }
            v
        })
        .collect()
}

/// What the basis motion `v` moves and how; `None` when it moves no entity.
fn motion(
    v: &[f64],
    owners: &[Option<(SketchEntityId, Axis)>],
    result: &SolveResult,
    sketch: &SketchData,
) -> Option<FreeMotion> {
    let mut entities: Vec<SketchEntityId> = Vec::new();
    let mut seen: HashSet<SketchEntityId> = HashSet::new();
    let mut moves: Vec<PointMove> = Vec::new();
    let mut radius_changes = false;
    for (column, &d) in v.iter().enumerate() {
        if d.abs() <= MOVE_EPS {
            continue;
        }
        let Some((id, axis)) = owners.get(column).copied().flatten() else {
            continue;
        };
        if seen.insert(id) {
            entities.push(id);
        }
        if axis == Axis::Radius {
            radius_changes = true;
            continue;
        }
        let at = match moves.iter().position(|m| m.entity == id) {
            Some(at) => at,
            None => {
                moves.push(PointMove {
                    entity: id,
                    dx: 0.0,
                    dy: 0.0,
                });
                moves.len() - 1
            }
        };
        match axis {
            Axis::X => moves[at].dx = d,
            _ => moves[at].dy = d,
        }
    }
    if entities.is_empty() {
        return None;
    }
    let kind = classify::classify(&moves, radius_changes, result, sketch);
    Some(FreeMotion {
        entities,
        moves,
        kind,
    })
}

/// Whether `a` and `b` are one component, relative to their size.
fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= MOVE_EPS * a.abs().max(b.abs()).max(1.0)
}
