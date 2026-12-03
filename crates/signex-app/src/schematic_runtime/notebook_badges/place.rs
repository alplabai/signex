//! Where a part's or label's row of Notebook flags stands (#3210, mockup
//! rows 165 and 197): the row, one flag per kind, is placed as one badge,
//! at the first corner of the target's box where it covers no part (its
//! pins and pin names are inside its box), no net label and no row placed
//! before it; the top-right corner when none is free. The
//! choice is made once for the sheet, at the sheet's fit zoom, so it does
//! not change while panning or zooming. See `docs/NOTEBOOK_ANNOTATIONS.md`,
//! "Notebook badges".

use signex_renderer::schematic::AnnotationFlagMetrics;
use signex_types::schematic::Aabb;

use super::{badge_metrics, metrics};

/// The canvas size, logical px, the placement assumes the sheet is fitted
/// into: the badges are sized for that zoom while the corners are chosen.
const FIT_CANVAS_PX: (f64, f64) = (1000.0, 700.0);
/// The zoom used when the sheet's paper has no usable size.
const FALLBACK_SCALE: f32 = 4.0;

/// A corner of the target's box, in the order they are tried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BadgeCorner {
    TopRight,
    TopLeft,
    BottomRight,
    BottomLeft,
}

const CORNERS: [BadgeCorner; 4] = [
    BadgeCorner::TopRight,
    BadgeCorner::TopLeft,
    BadgeCorner::BottomRight,
    BadgeCorner::BottomLeft,
];

/// The zoom, screen px per mm, at which a `paper` sheet (width, height mm)
/// fills the assumed canvas: badges are placed at the size they have there.
pub(crate) fn placement_scale(paper: (f64, f64)) -> f32 {
    let (w, h) = paper;
    let scale = (FIT_CANVAS_PX.0 / w).min(FIT_CANVAS_PX.1 / h);
    if scale.is_finite() && scale > 0.0 {
        scale as f32
    } else {
        FALLBACK_SCALE
    }
}

/// The pole's foot of a badge at `corner` of `target`, sized by `m`: the
/// badge sits outside the box, touching it at that corner.
pub(crate) fn foot_at(corner: BadgeCorner, target: &Aabb, m: &AnnotationFlagMetrics) -> [f32; 2] {
    let y = match corner {
        BadgeCorner::TopRight | BadgeCorner::TopLeft => target.min_y,
        BadgeCorner::BottomRight | BadgeCorner::BottomLeft => target.max_y + f64::from(m.pole_mm),
    };
    [foot_x(corner, target, m) as f32, y as f32]
}

/// The x of the pole's foot of a badge at `corner` of `target`.
fn foot_x(corner: BadgeCorner, target: &Aabb, m: &AnnotationFlagMetrics) -> f64 {
    // A left badge ends one stroke short of the target's left edge, as a
    // right one starts one stroke inside its right edge: ending exactly on
    // the edge put the pennant a rounding error over a neighbour flush with
    // that edge, so the corner never read as free.
    match corner {
        BadgeCorner::TopRight | BadgeCorner::BottomRight => target.max_x,
        BadgeCorner::TopLeft | BadgeCorner::BottomLeft => {
            target.min_x - f64::from(m.pennant_width_mm) - f64::from(m.stroke_mm)
        }
    }
}

/// The world box a badge with its pole's foot at `foot` covers: the pole
/// and the pennant.
#[cfg(test)]
pub(crate) fn badge_box(foot: [f32; 2], m: &AnnotationFlagMetrics) -> Aabb {
    let [x, y] = foot.map(f64::from);
    Aabb::new(
        x - f64::from(m.stroke_mm),
        y - f64::from(m.pole_mm),
        x + f64::from(m.pennant_width_mm),
        y,
    )
}

/// The world box, pole and pennant, of the badge standing at `corner` of
/// `target`, kept in f64 from the target's edges: the f32 foot put a top
/// row a rounding error over a neighbour whose top is flush with the
/// target's (a bottom row over a flush bottom), so that corner never read
/// as free.
fn corner_box(corner: BadgeCorner, target: &Aabb, m: &AnnotationFlagMetrics) -> Aabb {
    let (width, pole) = (f64::from(m.pennant_width_mm), f64::from(m.pole_mm));
    let stroke = f64::from(m.stroke_mm);
    let x = foot_x(corner, target, m);
    let (top, bottom) = match corner {
        BadgeCorner::TopRight | BadgeCorner::TopLeft => (target.min_y - pole, target.min_y),
        BadgeCorner::BottomRight | BadgeCorner::BottomLeft => (target.max_y, target.max_y + pole),
    };
    Aabb::new(x - stroke, top, x + width, bottom)
}

/// The gap between two flags of a row, world mm: the step from one pole to
/// the next less a one-digit pennant.
fn gap_mm(m: &AnnotationFlagMetrics) -> f32 {
    m.step_mm - m.pennant_width_mm
}

/// The sizes of a row of flags showing `counts` at `scale`: one flag's,
/// with the pennant as wide as the whole row, so the row is placed, and
/// its box taken, as one badge.
pub(crate) fn row_metrics(scale: f32, counts: &[u32]) -> AnnotationFlagMetrics {
    let m = metrics(scale);
    let widths: f32 = (counts.iter())
        .map(|&count| badge_metrics(scale, count).pennant_width_mm)
        .sum();
    let gaps = gap_mm(&m) * counts.len().saturating_sub(1) as f32;
    AnnotationFlagMetrics {
        pennant_width_mm: widths + gaps,
        ..m
    }
}

/// The poles' feet of a row of flags showing `counts` at `scale`, the
/// first at `first`, each one pennant and a gap after the one before.
pub(crate) fn row_feet(first: [f32; 2], counts: &[u32], scale: f32) -> Vec<[f32; 2]> {
    let gap = gap_mm(&metrics(scale));
    let mut x = first[0];
    (counts.iter())
        .map(|&count| {
            let foot = [x, first[1]];
            x += badge_metrics(scale, count).pennant_width_mm + gap;
            foot
        })
        .collect()
}

/// One target to place a row of flags on: its box and, in `obstacles`,
/// its own entry (which its row may touch), and the count each flag of
/// the row shows (a longer count widens a pennant).
pub(crate) struct Target {
    pub bbox: Aabb,
    pub own: Option<usize>,
    pub counts: Vec<u32>,
}

/// The corner of each target's row, in order, at zoom `scale`. A row takes
/// the first corner whose box overlaps no obstacle but its own target and
/// no row placed before it, else the top-right corner.
pub(crate) fn choose_corners(
    targets: &[Target],
    obstacles: &[Aabb],
    scale: f32,
) -> Vec<BadgeCorner> {
    let mut taken: Vec<Aabb> = Vec::with_capacity(targets.len());
    let mut corners = Vec::with_capacity(targets.len());
    for target in targets {
        let m = row_metrics(scale, &target.counts);
        let free = |corner: BadgeCorner| {
            let area = corner_box(corner, &target.bbox, &m);
            let covers_obstacle = obstacles
                .iter()
                .enumerate()
                .any(|(i, o)| Some(i) != target.own && o.overlaps_interior(&area));
            !covers_obstacle && !taken.iter().any(|t| t.overlaps_interior(&area))
        };
        let corner = CORNERS
            .into_iter()
            .find(|&c| free(c))
            .unwrap_or(BadgeCorner::TopRight);
        taken.push(corner_box(corner, &target.bbox, &m));
        corners.push(corner);
    }
    corners
}
